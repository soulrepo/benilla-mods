//! `C_Item.GetItemStats` / `GetItemStatDelta` (ClassicAPI's `src/item/Stats.cpp`), on its stat
//! accumulator (`src/item/StatAccum.cpp`): the template's stat slots, armor, resistances and block,
//! its on-equip spells' stat auras, and a random suffix's enchants, keyed by the later clients'
//! global-string names. `GetSpellBonusHealing` (`src/spell/BonusDamage.cpp`) sums over it.

use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::{Lua, Value};

use crate::script::Model;

/// `SpellItemEnchantment.dbc`'s three effects per row: `(type, EffectPointsMin, EffectArg)`.
static ENCHANTS: OnceLock<HashMap<u32, [(u32, i32, i32); 3]>> = OnceLock::new();
/// `ItemRandomProperties.dbc`'s five enchant ids per row.
static SUFFIXES: OnceLock<HashMap<u32, [u32; 5]>> = OnceLock::new();

/// Seat the two tables, once (the mod's `app/stats.rs`).
pub fn set_tables(enchants: HashMap<u32, [(u32, i32, i32); 3]>, suffixes: HashMap<u32, [u32; 5]>) {
    let _ = ENCHANTS.set(enchants);
    let _ = SUFFIXES.set(suffixes);
}

/// The keys `AddByKey` ever writes, in upstream's order.
const KEYS: [&str; 39] = [
    "ITEM_MOD_MANA_SHORT",
    "ITEM_MOD_HEALTH_SHORT",
    "ITEM_MOD_AGILITY_SHORT",
    "ITEM_MOD_STRENGTH_SHORT",
    "ITEM_MOD_INTELLECT_SHORT",
    "ITEM_MOD_SPIRIT_SHORT",
    "ITEM_MOD_STAMINA_SHORT",
    "RESISTANCE0_NAME",
    "RESISTANCE1_NAME",
    "RESISTANCE2_NAME",
    "RESISTANCE3_NAME",
    "RESISTANCE4_NAME",
    "RESISTANCE5_NAME",
    "RESISTANCE6_NAME",
    "ITEM_MOD_ATTACK_POWER_SHORT",
    "ITEM_MOD_RANGED_ATTACK_POWER_SHORT",
    "ITEM_MOD_CRIT_MELEE_RATING",
    "ITEM_MOD_CRIT_RANGED_RATING",
    "ITEM_MOD_HIT_MELEE_RATING",
    "ITEM_MOD_HIT_RANGED_RATING",
    "ITEM_MOD_HIT_SPELL_RATING",
    "ITEM_MOD_CRIT_SPELL_RATING",
    "ITEM_MOD_SPELL_DAMAGE_DONE_SHORT",
    "ITEM_MOD_HOLY_SPELL_DAMAGE_DONE_SHORT",
    "ITEM_MOD_FIRE_SPELL_DAMAGE_DONE_SHORT",
    "ITEM_MOD_NATURE_SPELL_DAMAGE_DONE_SHORT",
    "ITEM_MOD_FROST_SPELL_DAMAGE_DONE_SHORT",
    "ITEM_MOD_SHADOW_SPELL_DAMAGE_DONE_SHORT",
    "ITEM_MOD_ARCANE_SPELL_DAMAGE_DONE_SHORT",
    "ITEM_MOD_SPELL_HEALING_DONE_SHORT",
    "ITEM_MOD_SPELL_PENETRATION",
    "ITEM_MOD_ARMOR_PENETRATION_RATING",
    "ITEM_MOD_MANA_REGENERATION",
    "ITEM_MOD_HEALTH_REGEN",
    "ITEM_MOD_DEFENSE_SKILL_RATING",
    "ITEM_MOD_DODGE_RATING",
    "ITEM_MOD_PARRY_RATING",
    "ITEM_MOD_BLOCK_RATING",
    "ITEM_MOD_BLOCK_VALUE",
];

struct Accum([i64; 39]);

impl Accum {
    fn add(&mut self, key: Option<&str>, delta: i64) {
        let Some(key) = key else { return };
        if delta == 0 {
            return;
        }
        if let Some(i) = KEYS.iter().position(|k| *k == key) {
            self.0[i] += delta;
        }
    }
}

/// The template's `ItemModType`: 0 mana, 1 health, 3 agility, 4 strength, 5 intellect, 6 spirit,
/// 7 stamina.
fn item_mod_key(t: i64) -> Option<&'static str> {
    Some(match t {
        0 => "ITEM_MOD_MANA_SHORT",
        1 => "ITEM_MOD_HEALTH_SHORT",
        3 => "ITEM_MOD_AGILITY_SHORT",
        4 => "ITEM_MOD_STRENGTH_SHORT",
        5 => "ITEM_MOD_INTELLECT_SHORT",
        6 => "ITEM_MOD_SPIRIT_SHORT",
        7 => "ITEM_MOD_STAMINA_SHORT",
        _ => return None,
    })
}

/// `SPELL_AURA_MOD_STAT`'s misc, the UnitStat index.
fn unit_stat_key(s: i32) -> Option<&'static str> {
    Some(match s {
        0 => "ITEM_MOD_STRENGTH_SHORT",
        1 => "ITEM_MOD_AGILITY_SHORT",
        2 => "ITEM_MOD_STAMINA_SHORT",
        3 => "ITEM_MOD_INTELLECT_SHORT",
        4 => "ITEM_MOD_SPIRIT_SHORT",
        _ => return None,
    })
}

fn resist_key(school: i32) -> Option<&'static str> {
    usize::try_from(school).ok().and_then(|s| KEYS[7..14].get(s)).copied()
}

fn school_damage_key(school: i32) -> Option<&'static str> {
    (1..=6).contains(&school).then(|| KEYS[22 + school as usize])
}

const MAGIC_SCHOOLS: i32 = 0x7E;

/// `AddSpellStatAuras`: a spell's stat and resistance auras at their fixed-die value.
fn add_spell(acc: &mut Accum, spell: u32, sign: i64) {
    let Some(row) = super::spell::row(spell) else { return };
    let melee_ap = row.auras.iter().any(|a| a.0 == 99);
    for &(aura, misc, v) in &row.auras {
        let v = sign * i64::from(v);
        match aura {
            29 => acc.add(unit_stat_key(misc), v),
            34 => acc.add(Some("ITEM_MOD_HEALTH_SHORT"), v),
            35 if misc == 0 => acc.add(Some("ITEM_MOD_MANA_SHORT"), v),
            22 => {
                for school in 0..=6 {
                    if misc & (1 << school) != 0 {
                        acc.add(resist_key(school), v);
                    }
                }
            }
            99 => acc.add(Some("ITEM_MOD_ATTACK_POWER_SHORT"), v),
            124 if !melee_ap => acc.add(Some("ITEM_MOD_RANGED_ATTACK_POWER_SHORT"), v),
            52 => {
                acc.add(Some("ITEM_MOD_CRIT_MELEE_RATING"), v);
                acc.add(Some("ITEM_MOD_CRIT_RANGED_RATING"), v);
            }
            54 => {
                acc.add(Some("ITEM_MOD_HIT_MELEE_RATING"), v);
                acc.add(Some("ITEM_MOD_HIT_RANGED_RATING"), v);
            }
            55 => acc.add(Some("ITEM_MOD_HIT_SPELL_RATING"), v),
            57 | 71 => acc.add(Some("ITEM_MOD_CRIT_SPELL_RATING"), v),
            47 => acc.add(Some("ITEM_MOD_PARRY_RATING"), v),
            49 => acc.add(Some("ITEM_MOD_DODGE_RATING"), v),
            51 => acc.add(Some("ITEM_MOD_BLOCK_RATING"), v),
            13 => {
                let magic = misc & MAGIC_SCHOOLS;
                if magic == MAGIC_SCHOOLS {
                    acc.add(Some("ITEM_MOD_SPELL_DAMAGE_DONE_SHORT"), v);
                } else {
                    for school in 1..=6 {
                        if magic & (1 << school) != 0 {
                            acc.add(school_damage_key(school), v);
                        }
                    }
                }
            }
            135 => acc.add(Some("ITEM_MOD_SPELL_HEALING_DONE_SHORT"), v),
            123 => {
                if misc & 1 != 0 {
                    acc.add(Some("ITEM_MOD_ARMOR_PENETRATION_RATING"), -v);
                }
                if misc & MAGIC_SCHOOLS != 0 {
                    acc.add(Some("ITEM_MOD_SPELL_PENETRATION"), -v);
                }
            }
            85 if misc == 0 => acc.add(Some("ITEM_MOD_MANA_REGENERATION"), v),
            161 => acc.add(Some("ITEM_MOD_HEALTH_REGEN"), v),
            158 => acc.add(Some("ITEM_MOD_BLOCK_VALUE"), v),
            30 if misc == 95 => acc.add(Some("ITEM_MOD_DEFENSE_SKILL_RATING"), v),
            _ => {}
        }
    }
}

/// `ApplyEnchant`: an equip spell (3), a resistance (4) or a direct stat (5).
fn add_enchant(acc: &mut Accum, id: u32, sign: i64) {
    let Some(row) = ENCHANTS.get().and_then(|m| m.get(&id)) else { return };
    for &(kind, amount, arg) in row {
        match kind {
            3 => add_spell(acc, arg as u32, sign),
            4 => acc.add(resist_key(arg), sign * i64::from(amount)),
            5 => acc.add(item_mod_key(i64::from(arg)), sign * i64::from(amount)),
            _ => {}
        }
    }
}

/// `ApplyRandomSuffix`.
fn add_suffix(acc: &mut Accum, suffix: i64, sign: i64) {
    let Ok(suffix) = u32::try_from(suffix) else { return };
    if let Some(row) = SUFFIXES.get().and_then(|m| m.get(&suffix)) {
        for &e in row.iter().filter(|&&e| e != 0) {
            add_enchant(acc, e, sign);
        }
    }
}

/// `AccumulateRecord` plus the suffix, and `ComputeDPS`; `None` for an uncached template.
fn accumulate(model: &Model, acc: &mut Accum, id: u32, suffix: i64, sign: i64) -> Option<f64> {
    let t = model.item_templates.get(&id)?;
    for &(kind, value) in &t.stats {
        acc.add(item_mod_key(i64::from(kind)), sign * i64::from(value));
    }
    acc.add(Some("RESISTANCE0_NAME"), sign * i64::from(t.armor));
    for (i, &r) in t.resistances.iter().enumerate() {
        acc.add(Some(KEYS[8 + i]), sign * i64::from(r));
    }
    acc.add(Some("ITEM_MOD_BLOCK_VALUE"), sign * i64::from(t.block));
    // The on-equip spells (trigger 1). Deviation: read off the tooltip's spell lines, which
    // leave out a spell with no description.
    for line in t.spell_lines.iter().filter(|l| l.trigger == 1) {
        add_spell(acc, line.spell_id, sign);
    }
    add_suffix(acc, suffix, sign);
    if t.delay_ms == 0 {
        return Some(0.0);
    }
    let avg: f64 = t.damages.iter().map(|d| (f64::from(d.0) + f64::from(d.1)) * 0.5).sum();
    Some(if avg <= 0.0 { 0.0 } else { avg / (f64::from(t.delay_ms) / 1000.0) })
}

/// What `GetSpellBonusHealing` reads off the player's objects.
pub struct HealingNow;

/// [`HealingNow`]'s answer.
#[derive(Clone, Debug, Default)]
pub struct Healing {
    /// The items in equipment slots 1 to 19.
    pub worn: Vec<WornItem>,
    /// `UNIT_FIELD_STAT4` and `UNIT_FIELD_RESISTANCES[0]`.
    pub spirit: i32,
    pub armor: i32,
    /// `Turtle::Detected`, which gives aura 199 its meaning.
    pub turtle: bool,
}

/// A worn item: its entry, random property, permanent and temporary enchant.
#[derive(Clone, Copy, Debug, Default)]
pub struct WornItem {
    pub entry: u32,
    pub property: u32,
    pub enchants: [i32; 2],
}

impl crate::script::live::LiveQuery for HealingNow {
    type Answer = Healing;
}

/// Set `.0`'s bonuses off `ItemSet.dbc`, `(members needed, spell)`.
pub struct SetBonusesNow(pub u32);

impl crate::script::live::LiveQuery for SetBonusesNow {
    type Answer = Vec<(u32, u32)>;
}

/// `AddSpellHealingAuras` (`spell/BonusDamage.cpp`): the healing done (135), the healing of spirit
/// (175) and, on a Turtle server, of armor (199, `turtle/HealingAura.cpp`) a spell's auras give.
fn spell_healing(spell: u32, h: &Healing) -> i64 {
    let Some(row) = super::spell::row(spell) else { return 0 };
    row.auras
        .iter()
        .map(|&(aura, _, amount)| match aura {
            135 => i64::from(amount),
            175 => i64::from(h.spirit) * i64::from(amount) / 100,
            199 if h.turtle => i64::from(h.armor) * i64::from(amount) / 100,
            _ => 0,
        })
        .sum()
}

/// `ComputeHealing`: the gear's flat healing, its earned set bonuses, the player's buffs and the
/// known passive spells. Upstream keeps the sum until gear, a buff or a spell changes; this reads
/// it at the call.
fn bonus_healing(lua: &Lua) -> i64 {
    const HEALING: &str = "ITEM_MOD_SPELL_HEALING_DONE_SHORT";
    let Some(h) = crate::script::live::ask(lua, &HealingNow) else { return 0 };
    let mut acc = Accum([0; 39]);
    let mut sets: Vec<(u32, u32)> = Vec::new();
    let buffs: Vec<u32> = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        for w in &h.worn {
            let _ = accumulate(&model, &mut acc, w.entry, i64::from(w.property), 1);
            for &e in &w.enchants {
                add_enchant(&mut acc, e as u32, 1);
            }
            let set = model.item_templates.get(&w.entry).map_or(0, |t| t.item_set);
            if set != 0 {
                match sets.iter_mut().find(|s| s.0 == set) {
                    Some(s) => s.1 += 1,
                    None => sets.push((set, 1)),
                }
            }
        }
        model.player_auras.iter().map(|a| a.spell_id).collect()
    };
    let mut total = KEYS.iter().position(|k| *k == HEALING).map_or(0, |i| acc.0[i]);
    for (set, worn) in sets {
        for (needed, spell) in crate::script::live::ask(lua, &SetBonusesNow(set)).unwrap_or_default() {
            if needed <= worn {
                total += spell_healing(spell, &h);
            }
        }
    }
    total += buffs.into_iter().map(|id| spell_healing(id, &h)).sum::<i64>();
    let passive = |id: &u32| super::spell::row(*id).is_some_and(|r| r.attributes & 0x40 != 0);
    total + super::spell::known_spells(lua).into_iter().filter(passive).map(|id| spell_healing(id, &h)).sum::<i64>()
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.globals().set("GetSpellBonusHealing", lua.create_function(|lua, ()| Ok(bonus_healing(lua)))?)?;
    // __classicapi_item_stats(id1, suffix1[, id2, suffix2]) -> table | nil: the first item's stats,
    // less the second's when given; only non-zero entries, the DPS (or its difference) under
    // ITEM_MOD_DAMAGE_PER_SECOND_SHORT. nil when an item is not cached.
    lua.globals().set(
        "__classicapi_item_stats",
        lua.create_function(
            |lua, (id1, sfx1, id2, sfx2): (u32, i64, Option<u32>, Option<i64>)| {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let mut acc = Accum([0; 39]);
                let Some(mut dps) = accumulate(&model, &mut acc, id1, sfx1, 1) else {
                    return Ok(Value::Nil);
                };
                if let Some(id2) = id2 {
                    let Some(dps2) = accumulate(&model, &mut acc, id2, sfx2.unwrap_or(0), -1) else {
                        return Ok(Value::Nil);
                    };
                    dps -= dps2;
                }
                drop(model);
                let t = lua.create_table()?;
                for (key, &v) in KEYS.iter().zip(&acc.0) {
                    if v != 0 {
                        t.set(*key, v)?;
                    }
                }
                if dps.abs() > 1e-6 {
                    t.set("ITEM_MOD_DAMAGE_PER_SECOND_SHORT", dps)?;
                }
                Ok(Value::Table(t))
            },
        )?,
    )?;
    Ok(())
}
