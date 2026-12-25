//! The last of ClassicAPI's plain functions: what they ask the app, and the pieces their Lua half
//! (`ui/lua/tail.lua`) reads.

use mlua::{Lua, MultiValue, Value};

use crate::script::live::{ask, LiveQuery};
use crate::script::Model;

/// One field of an item's record, by its `C_Item.GetItemData` key.
pub enum Field {
    Num(f64),
    Text(String),
    List(Vec<f64>),
    /// `[key] = value`.
    Map(Vec<(u32, f64)>),
    Rows(Vec<Vec<(&'static str, f64)>>),
}

/// The cached record of an item (`item/GetData.cpp`), `None` for one not held.
pub struct ItemDataNow(pub u32);
impl LiveQuery for ItemDataNow {
    type Answer = Option<Vec<(&'static str, Field)>>;
}

/// Whether a spell goes past every one of an arm's auras (the caster validator's scan).
pub struct ArmExemptNow(pub u32, pub Vec<u32>);
impl LiveQuery for ArmExemptNow {
    type Answer = bool;
}

/// `Spell::Range::CastVsUnit`: the spell, the unit, and whether the pet casts it. `None` where the
/// range says nothing of the unit.
pub struct CastRangeNow {
    pub spell: u32,
    pub unit: u64,
    pub pet: bool,
}
impl LiveQuery for CastRangeNow {
    type Answer = Option<bool>;
}

/// `Spell::Cooldown::ReportsGlobalCooldown` of a spell in the player's or the pet's list, with the
/// cooldown it has now: `(start seconds, duration seconds, enabled, on the global cooldown)`.
pub struct SpellCooldownNow {
    pub spell: u32,
    pub pet: bool,
}
impl LiveQuery for SpellCooldownNow {
    type Answer = bool;
}

/// The gossip point of interest: name, icon, x, y, map, flags.
pub struct PoiNow;
impl LiveQuery for PoiNow {
    type Answer = Option<(String, u32, f32, f32, u32, u32)>;
}

/// The spells the player's class and race get at a level, 0 for the player's own.
pub struct LevelSpellsNow(pub u32);
impl LiveQuery for LevelSpellsNow {
    type Answer = Vec<u32>;
}

/// Whether the player is channeling at a game object someone else made.
pub struct RitualNow;
impl LiveQuery for RitualNow {
    type Answer = bool;
}

/// A game object's cached template: name, type, display ID.
pub struct ObjectRecordNow(pub u32);
impl LiveQuery for ObjectRecordNow {
    type Answer = Option<(String, u32, u32)>;
}

const EFFECT_DISENCHANT: u32 = 99;

fn guid_of(lua: &Lua, token: &Value) -> Option<u64> {
    let Value::String(s) = token else { return None };
    let model = lua.app_data_ref::<Model>()?;
    crate::script::unit::guid_of(lua, &model, &s.to_string_lossy()).ok().flatten().filter(|&g| g != 0)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_spell_school(spell) -> the school's bit; nil for an unknown spell.
    g.set(
        "__classicapi_spell_school",
        lua.create_function(|_, id: u32| Ok(super::spell::row(id).map(|r| r.school_mask)))?,
    )?;
    // __classicapi_exempt(spell, aura, ...): whether the spell goes past every such aura on me.
    g.set(
        "__classicapi_exempt",
        lua.create_function(|lua, (id, auras): (u32, mlua::Variadic<u32>)| {
            Ok(ask(lua, &ArmExemptNow(id, auras.to_vec())).unwrap_or(false))
        })?,
    )?;
    // __classicapi_book_spell(slot) -> the spell of a slot of the player's book.
    g.set(
        "__classicapi_book_spell",
        lua.create_function(|lua, slot: usize| {
            let Some(model) = lua.app_data_ref::<Model>() else { return Ok(None) };
            Ok(crate::script::spellbook::player_ids(lua, &model).get(slot.wrapping_sub(1)).copied())
        })?,
    )?;
    // __classicapi_cast_range(spell, unit, pet) -> true, false, or nil where range says nothing.
    g.set(
        "__classicapi_cast_range",
        lua.create_function(|lua, (spell, unit, pet): (u32, Value, bool)| {
            let Some(unit) = guid_of(lua, &unit) else { return Ok(None) };
            Ok(ask(lua, &CastRangeNow { spell, unit, pet }).flatten())
        })?,
    )?;
    // __classicapi_spell_cooldown(spell, pet) -> start, duration, enabled, on the global cooldown.
    g.set(
        "__classicapi_spell_cooldown",
        lua.create_function(|lua, (spell, pet): (u32, bool)| {
            use crate::script::CooldownQuery as Q;
            let query = if pet { Q::PetSpell(spell) } else { Q::Spell(spell) };
            let now = crate::script::clock::now(lua);
            Ok(match crate::script::cooldown_read::read_live(lua, query).flatten() {
                Some((start, duration, enabled)) => {
                    let gcd = ask(lua, &SpellCooldownNow { spell, pet }).unwrap_or(false);
                    (crate::script::clock::held_start(start, enabled, now), duration, enabled, gcd)
                }
                None => (0.0, 0.0, true, false),
            })
        })?,
    )?;
    // __classicapi_item_data(itemID) -> every static field of a cached item.
    g.set(
        "__classicapi_item_data",
        lua.create_function(|lua, id: u32| {
            let Some(fields) = ask(lua, &ItemDataNow(id)).flatten() else { return Ok(None) };
            let t = lua.create_table()?;
            for (key, field) in fields {
                match field {
                    Field::Num(n) => t.set(key, n)?,
                    Field::Text(s) => t.set(key, s)?,
                    Field::List(l) => t.set(key, lua.create_sequence_from(l)?)?,
                    Field::Map(m) => {
                        let row = lua.create_table()?;
                        for (k, v) in m {
                            row.raw_set(k, v)?;
                        }
                        t.set(key, row)?;
                    }
                    Field::Rows(rows) => {
                        let list = lua.create_table()?;
                        for (i, r) in rows.into_iter().enumerate() {
                            let row = lua.create_table()?;
                            for (k, v) in r {
                                row.set(k, v)?;
                            }
                            list.raw_set(i + 1, row)?;
                        }
                        t.set(key, list)?;
                    }
                }
            }
            let kind = |k: &str| t.get::<Option<u32>>(k).map(Option::unwrap_or_default);
            let (class, sub, inv, family) =
                (kind("classID")?, kind("subclassID")?, kind("inventoryType")?, kind("bagFamily")?);
            let (class_name, sub_name) = super::items::type_names(class, sub);
            t.set("className", class_name)?;
            t.set("subclassName", sub_name)?;
            t.set("equipLoc", crate::script::tooltip_item::octo_inv_type(inv).unwrap_or(""))?;
            t.set("bagFamily", super::items::bag_family_mask(family, class, sub))?;
            Ok(Some(t))
        })?,
    )?;
    // __classicapi_poi() -> name, icon, x, y, map, flags.
    g.set(
        "__classicapi_poi",
        lua.create_function(|lua, ()| {
            let Some((name, icon, x, y, map, flags)) = ask(lua, &PoiNow).flatten() else {
                return Ok(MultiValue::new());
            };
            Ok(MultiValue::from_vec(vec![
                Value::String(lua.create_string(name)?),
                Value::Integer(icon.into()),
                Value::Number(x.into()),
                Value::Number(y.into()),
                Value::Integer(map.into()),
                Value::Integer(flags.into()),
            ]))
        })?,
    )?;
    g.set(
        "__classicapi_level_spells",
        lua.create_function(|lua, level: u32| {
            lua.create_sequence_from(ask(lua, &LevelSpellsNow(level)).unwrap_or_default())
        })?,
    )?;
    g.set(
        "__classicapi_knows_disenchant",
        lua.create_function(|lua, ()| {
            let known = super::spell::known_spells(lua);
            Ok(known.into_iter().filter_map(super::spell::row).any(|r| r.effects.contains(&EFFECT_DISENCHANT)))
        })?,
    )?;
    g.set("IsAssistingRitual", lua.create_function(|lua, ()| Ok(ask(lua, &RitualNow).unwrap_or(false)))?)?;
    g.set(
        "__classicapi_object_record",
        lua.create_function(|lua, id: u32| {
            Ok(match ask(lua, &ObjectRecordNow(id)).flatten() {
                Some((name, kind, display)) => (Some(name), Some(kind), Some(display)),
                None => (None, None, None),
            })
        })?,
    )?;
    // __classicapi_unit_on_quest(unit, questID)
    g.set(
        "__classicapi_unit_on_quest",
        lua.create_function(|lua, (unit, quest): (String, u32)| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            if crate::script::unit::guid_of(lua, &model, &unit).ok().flatten().is_none() {
                return Ok(false);
            }
            let v = crate::script::unit::view(lua, &model, &unit);
            Ok(quest != 0 && v.is_some_and(|v| v.has_object && v.quest_log.iter().any(|s| s[0] == quest)))
        })?,
    )?;
    // __classicapi_pet_slot(index) -> the 1-based slot's name, texture, isToken, active, autocast
    // allowed and on, spell.
    g.set(
        "__classicapi_pet_slot",
        lua.create_function(|lua, index: u32| {
            let Some(v) = crate::script::pet::slot_now(lua, index).filter(|v| v.packed != 0) else {
                return Ok(MultiValue::new());
            };
            let text = |s: &Option<String>| match s {
                Some(s) => Ok(Value::String(lua.create_string(s)?)),
                None => Ok::<_, mlua::Error>(Value::Nil),
            };
            Ok(MultiValue::from_vec(vec![
                text(&v.name)?,
                text(&v.texture)?,
                Value::Boolean(v.is_token),
                Value::Boolean(v.active),
                Value::Boolean(v.autocast_allowed),
                Value::Boolean(v.autocast_enabled),
                v.spell_id.map_or(Value::Nil, |s| Value::Integer(s.into())),
            ]))
        })?,
    )?;
    // __classicapi_pet_usable(spell): the pet bar's usability of the pet's spell.
    g.set(
        "__classicapi_pet_usable",
        lua.create_function(|lua, spell: u32| {
            let q = super::spellchecks::SpellUsableNow { spell, pet_book: true, in_pet_book: true };
            Ok(ask(lua, &q).unwrap_or((false, false)).0)
        })?,
    )?;
    Ok(())
}
