//! ClassicAPI's spell tests: `IsUsableSpell` and `C_Spell.IsSpellUsable` (`spell/Usable.cpp`),
//! `IsHelpfulSpell` / `IsHarmfulSpell` (`spell/Info.cpp`), `SpellHasRange` (`spell/HasRange.cpp`),
//! `GetSpellRadius` (`spell/Radius.cpp`), the level readers (`spell/Level.cpp`), the spellbook
//! slot tests (`spell/SlotTests.cpp`) and the expansion checks (`expansion/Level.cpp`).

use mlua::{Lua, MultiValue, Value};

use super::spell::{as_id, book_slot_id, name_to_spell, resolve_info_args, resolve_spell_id, row, SpellRow};

/// `IsUsableSpell`'s ask: the spell, whether the slot form named the pet book, and whether the
/// pet's book holds it (the id form's fallback to the pet path).
#[derive(Clone, Copy, Debug)]
pub struct SpellUsableNow {
    pub spell: u32,
    pub pet_book: bool,
    pub in_pet_book: bool,
}

impl crate::script::live::LiveQuery for SpellUsableNow {
    /// `(usable, noMana)`.
    type Answer = (bool, bool);
}

/// The engine's has-range test for the player caster with a null target: either bound off zero.
#[derive(Clone, Copy, Debug)]
pub struct SpellHasRangeNow(pub u32);

impl crate::script::live::LiveQuery for SpellHasRangeNow {
    type Answer = bool;
}

/// `base` with the player's radius spell modifiers (op 6) applied for spell `.0`.
#[derive(Clone, Copy, Debug)]
pub struct SpellRadiusNow(pub u32, pub f32);

impl crate::script::live::LiveQuery for SpellRadiusNow {
    type Answer = f32;
}

/// `Expansion::kCurrentExpansionLevel` and `kMaxPlayerLevel`.
const EXPANSION_LEVEL: i64 = 0;
const MAX_PLAYER_LEVEL: i64 = 60;

/// `SPELL_EFFECT_APPLY_AURA`, `SPELL_EFFECT_APPLY_AREA_AURA_PARTY`, `SPELL_EFFECT_ATTACK`.
const EFFECT_APPLY_AURA: u32 = 6;
const EFFECT_AREA_AURA_PARTY: u32 = 35;
const EFFECT_ATTACK: u32 = 78;
const ATTR_PASSIVE: u32 = 0x40;

/// `IsHostileTarget`: the enemy-target implicit targets.
fn hostile_target(t: u32) -> bool {
    matches!(t, 6 | 15 | 16 | 25 | 28 | 36 | 47 | 53 | 54)
}

/// `IsFriendlyTarget`: the friendly-target implicit targets, self included.
fn friendly_target(t: u32) -> bool {
    matches!(t, 1 | 5 | 20 | 21 | 30 | 31 | 33 | 34 | 35 | 37 | 40 | 45 | 56 | 57 | 61 | 68 | 77 | 80)
}

/// `AnyEffectTarget`: either implicit target of any effect matches.
fn any_target(id: u32, pred: fn(u32) -> bool) -> bool {
    row(id).is_some_and(|r| r.targets_a.iter().chain(&r.targets_b).any(|&t| pred(t)))
}

/// `IsPositiveRankTarget`: the friendly targets the server's rank selection counts as positive.
fn positive_rank_target(t: u32) -> bool {
    matches!(t, 21 | 35 | 45 | 57 | 61 | 20 | 30 | 31 | 33 | 34 | 37 | 56)
}

/// `RequiredTargetLevel`: a ranked, non-passive positive aura above level 10 needs a target at
/// most ten levels below it; 0 for anything else.
fn required_target_level(r: &SpellRow) -> i64 {
    let level = i64::from(r.levels.0);
    if level <= 10 || r.attributes & ATTR_PASSIVE != 0 || r.rank.is_empty() {
        return 0;
    }
    let positive = (0..3).any(|i| {
        (r.effects[i] == EFFECT_APPLY_AURA && positive_rank_target(r.targets_a[i]))
            || r.effects[i] == EFFECT_AREA_AURA_PARTY
    });
    if positive { level - 10 } else { 0 }
}

/// Whether the pet's book holds `spell`.
fn in_pet_book(lua: &Lua, spell: u32) -> bool {
    let Some(model) = lua.app_data_ref::<crate::script::Model>() else { return false };
    crate::script::pet::book_now(lua, &model).slots.iter().any(|s| s.spell_id == spell)
}

fn usable(lua: &Lua, spell: u32, pet_book: bool) -> (bool, bool) {
    let in_pet = !pet_book && in_pet_book(lua, spell);
    crate::script::live::ask(lua, &SpellUsableNow { spell, pet_book, in_pet_book: in_pet })
        .unwrap_or((false, false))
}

fn has_range(lua: &Lua, spell: u32) -> bool {
    spell > 0 && crate::script::live::ask(lua, &SpellHasRangeNow(spell)).unwrap_or(false)
}

/// `PushRadiusForSpellID`: `(base, modified)`, or nothing for a spell with no radius.
fn radius(lua: &Lua, spell: u32) -> MultiValue {
    let Some(base) = row(spell).and_then(|r| r.base_radius) else { return MultiValue::new() };
    let modified = crate::script::live::ask(lua, &SpellRadiusNow(spell, base)).unwrap_or(base);
    MultiValue::from_vec(vec![Value::Number(f64::from(base)), Value::Number(f64::from(modified))])
}

/// `Spell::Lookup::BookTypeArg`: `"pet"` names the pet book, anything else the player's.
fn pet_arg(v: &Value) -> bool {
    matches!(v, Value::String(s) if s.as_bytes().eq_ignore_ascii_case(b"pet"))
}

/// The number at stack[1] as `ToNumber` reads it, `None` for a non-number.
fn number(lua: &Lua, v: &Value) -> Option<i64> {
    crate::script::binding_abi::is_number(lua, v.clone()).map(|n| if n.is_finite() { n as i64 } else { 0 })
}

/// `ReadSlot` (`spell/SlotTests.cpp`): a number is a book slot (`"pet"` the pet's), a string a
/// name in the books with a rank argument folded in as `Name(Rank)`. `Ok(None)` for a slot or name
/// the books do not hold; anything else raises `<fn>(): Invalid spell slot`.
fn read_slot(lua: &Lua, a1: &Value, a2: &Value, function: &str) -> mlua::Result<Option<(u32, bool)>> {
    if let Some(n) = number(lua, a1) {
        let pet = pet_arg(a2);
        return Ok(match book_slot_id(lua, n, pet) {
            0 => None,
            id => Some((id, pet)),
        });
    }
    if let Value::String(s) = a1 {
        let mut name = s.as_bytes().to_vec();
        if let Value::String(rank) = a2 {
            let rank = rank.to_str()?.to_string();
            let token = matches!(
                crate::script::unit::parse_unit_token(&rank),
                crate::script::unit::UnitTokenParse::Unit { .. } | crate::script::unit::UnitTokenParse::Nobody
            );
            if !token {
                name = format!("{}({rank})", String::from_utf8_lossy(&name)).into_bytes();
            }
        }
        return Ok(match name_to_spell(lua, &name) {
            (0, _) => None,
            found => Some(found),
        });
    }
    Err(mlua::Error::RuntimeError(format!("{function}(): Invalid spell slot")))
}

/// No values for `None`, as a C function returning 0; else the one boolean.
fn nothing_or(b: Option<bool>) -> MultiValue {
    b.map_or_else(MultiValue::new, |b| MultiValue::from_vec(vec![Value::Boolean(b)]))
}

fn flag(b: bool) -> Value {
    if b { Value::Integer(1) } else { Value::Nil }
}

fn ns(lua: &Lua, name: &str) -> mlua::Result<mlua::Table> {
    let g = lua.globals();
    match g.get::<Value>(name)? {
        Value::Table(t) => Ok(t),
        _ => {
            let t = lua.create_table()?;
            g.set(name, t.clone())?;
            Ok(t)
        }
    }
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let c_spell = ns(lua, "C_Spell")?;
    let c_book = ns(lua, "C_SpellBook")?;

    // IsUsableSpell(spellID) or IsUsableSpell(slot, bookType): 1/nil pairs, as IsUsableAction.
    g.set(
        "IsUsableSpell",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            let Some(n) = number(lua, &a1) else {
                return Err(mlua::Error::RuntimeError(
                    "Usage: IsUsableSpell(spellID) or IsUsableSpell(slot, bookType)".into(),
                ));
            };
            let (spell, pet) = if matches!(a2, Value::String(_)) {
                let pet = pet_arg(&a2);
                (book_slot_id(lua, n, pet), pet)
            } else {
                (as_id(n), false)
            };
            let (ok, no_mana) = usable(lua, spell, pet);
            Ok((flag(ok), flag(!ok && no_mana)))
        })?,
    )?;
    c_spell.set(
        "IsSpellUsable",
        lua.create_function(|lua, v: Value| {
            let (ok, no_mana) = usable(lua, resolve_spell_id(lua, &v), false);
            Ok((ok, !ok && no_mana))
        })?,
    )?;

    const HARMFUL_USAGE: &str = "Usage: IsHarmfulSpell(spellID | \"name\" | link) or IsHarmfulSpell(slot, bookType)";
    const HELPFUL_USAGE: &str = "Usage: IsHelpfulSpell(spellID | \"name\" | link) or IsHelpfulSpell(slot, bookType)";
    g.set(
        "IsHarmfulSpell",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            Ok(any_target(resolve_info_args(lua, &a1, &a2, HARMFUL_USAGE)?.0, hostile_target))
        })?,
    )?;
    g.set(
        "IsHelpfulSpell",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            Ok(any_target(resolve_info_args(lua, &a1, &a2, HELPFUL_USAGE)?.0, friendly_target))
        })?,
    )?;
    c_spell.set(
        "IsSpellHarmful",
        lua.create_function(|lua, v: Value| Ok(any_target(resolve_spell_id(lua, &v), hostile_target)))?,
    )?;
    c_spell.set(
        "IsSpellHelpful",
        lua.create_function(|lua, v: Value| Ok(any_target(resolve_spell_id(lua, &v), friendly_target)))?,
    )?;

    c_spell.set(
        "SpellHasRange",
        lua.create_function(|lua, v: Value| Ok(has_range(lua, resolve_spell_id(lua, &v))))?,
    )?;
    g.set(
        "SpellHasRange",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            let Some(slot) = number(lua, &a1) else { return Ok(false) };
            Ok(has_range(lua, book_slot_id(lua, slot, pet_arg(&a2))))
        })?,
    )?;

    c_spell.set(
        "GetSpellRadius",
        lua.create_function(|lua, v: Value| Ok(radius(lua, resolve_spell_id(lua, &v))))?,
    )?;
    g.set(
        "GetSpellRadius",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            let Some(slot) = number(lua, &a1) else { return Ok(MultiValue::new()) };
            Ok(radius(lua, book_slot_id(lua, slot, pet_arg(&a2))))
        })?,
    )?;

    // The level readers take a numeric id only; anything else is id 0, no spell.
    let required = lua.create_function(|lua, v: Value| {
        let id = number(lua, &v).map_or(0, as_id);
        Ok(row(id).map_or_else(MultiValue::new, |r| MultiValue::from_vec(vec![Value::Integer(required_target_level(r))])))
    })?;
    g.set("GetSpellRequiredTargetLevel", required.clone())?;
    c_spell.set("GetSpellRequiredTargetLevel", required)?;
    c_spell.set(
        "GetSpellLevelInfo",
        lua.create_function(|lua, v: Value| {
            let id = number(lua, &v).map_or(0, as_id);
            Ok(row(id).map_or_else(MultiValue::new, |r| {
                let (spell, base, max) = r.levels;
                MultiValue::from_vec(vec![
                    Value::Integer(spell.into()),
                    Value::Integer(base.into()),
                    Value::Integer(max.into()),
                ])
            }))
        })?,
    )?;
    c_book.set(
        "GetSpellLevelLearned",
        lua.create_function(|lua, v: Value| {
            let Some(n) = number(lua, &v) else {
                return Err(mlua::Error::RuntimeError("Usage: C_SpellBook.GetSpellLevelLearned(spellID)".into()));
            };
            Ok(if n <= 0 { 0 } else { row(as_id(n)).map_or(0, |r| i64::from(r.levels.1)) })
        })?,
    )?;

    // The spellbook slot tests.
    g.set(
        "IsAttackSpell",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            Ok(nothing_or(read_slot(lua, &a1, &a2, "IsAttackSpell")?
                .map(|(id, _)| row(id).is_some_and(|r| r.effects[0] == EFFECT_ATTACK))))
        })?,
    )?;
    g.set(
        "IsConsumableSpell",
        lua.create_function(|lua, args: MultiValue| {
            let a1 = args.front().cloned().unwrap_or(Value::Nil);
            let a2 = args.get(1).cloned().unwrap_or(Value::Nil);
            let id = match number(lua, &a1) {
                Some(n) if args.len() == 1 => as_id(n),
                _ => match read_slot(lua, &a1, &a2, "IsConsumableSpell")? {
                    Some((id, _)) => id,
                    None => return Ok(MultiValue::new()),
                },
            };
            Ok(nothing_or(Some(row(id).is_some_and(|r| r.reagents.iter().any(|&(item, n)| item != 0 && n > 0)))))
        })?,
    )?;

    // __classicapi_item_use_spell(itemID): the template's first "Use:" spell (trigger 0), off the
    // cache with no load fired (`OnUseSpellIDForItemID`); nil for none.
    g.set(
        "__classicapi_item_use_spell",
        lua.create_function(|lua, id: u32| {
            let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
            Ok(model
                .item_templates
                .get(&id)
                .and_then(|t| t.spell_lines.iter().find(|l| l.trigger == 0 && l.spell_id > 0))
                .map(|l| l.spell_id))
        })?,
    )?;
    // __classicapi_is_helpful(spellID) / __classicapi_is_harmful(spellID): the classifier behind
    // IsHelpfulSpell / IsHarmfulSpell, for the item tests.
    g.set("__classicapi_is_helpful", lua.create_function(|_, id: u32| Ok(any_target(id, friendly_target)))?)?;
    g.set("__classicapi_is_harmful", lua.create_function(|_, id: u32| Ok(any_target(id, hostile_target)))?)?;
    // __classicapi_cast_item(): the entry of the item whose cast is in flight, nil for none.
    g.set(
        "__classicapi_cast_item",
        lua.create_function(|lua, ()| Ok(crate::script::action::cast_view(lua).item))?,
    )?;

    // The expansion checks: this is the first expansion's client, levels capped at 60.
    for name in ["GetExpansionLevel", "GetAccountExpansionLevel", "GetClassicExpansionLevel"] {
        g.set(name, lua.create_function(|_, ()| Ok(EXPANSION_LEVEL))?)?;
    }
    g.set("GetMaxPlayerLevel", lua.create_function(|_, ()| Ok(MAX_PLAYER_LEVEL))?)?;
    g.set(
        "ClassicExpansionAtLeast",
        lua.create_function(|lua, v: Value| match number(lua, &v) {
            Some(n) => Ok(EXPANSION_LEVEL >= n),
            None => Err(mlua::Error::RuntimeError("Usage: ClassicExpansionAtLeast(expansionLevel)".into())),
        })?,
    )?;
    g.set(
        "ClassicExpansionAtMost",
        lua.create_function(|lua, v: Value| match number(lua, &v) {
            Some(n) => Ok(EXPANSION_LEVEL <= n),
            None => Err(mlua::Error::RuntimeError("Usage: ClassicExpansionAtMost(expansionLevel)".into())),
        })?,
    )?;
    Ok(())
}
