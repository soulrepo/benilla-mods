//! nampower's spell record readers over the client's Spell.dbc: `GetSpellRecField`,
//! `GetSpellNameAndRankForId`, and the (name, rank) to id map the spellbook helpers use.

use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Value};

/// The `Spell.dbc` columns nampower names that the installed addons read.
pub struct SpellRec {
    pub name: String,
    pub rank: String,
    pub school: u32,
    pub mechanic: u32,
    pub attributes: u32,
    pub attributes_ex: u32,
    pub attributes_ex3: u32,
    pub power_type: u32,
    pub mana_cost: u32,
    pub range_index: u32,
    pub casting_time_index: u32,
    pub duration_index: u32,
    pub stack_amount: u32,
    pub spell_family: u32,
    pub spell_family_flags: u64,
    pub recovery_ms: u32,
    pub category_recovery_ms: u32,
    /// `SpellDuration.dbc`'s base, ms; 0 for none.
    pub duration_ms: i32,
    /// The icon's path (`Interface\Icons\…`) and its `SpellIcon.dbc` id.
    pub icon: Option<String>,
    pub icon_id: u32,
    pub effect_apply_aura: [u32; 3],
    pub effect_implicit_target_a: [u32; 3],
    /// `SpellRange.dbc`'s min and max, yards.
    pub range: (f32, f32),
}

struct Table {
    rows: HashMap<u32, SpellRec>,
    /// (lower-case name, rank text) to its id.
    by_name_rank: HashMap<(String, String), u32>,
}

static SPELLS: OnceLock<Table> = OnceLock::new();

/// Seat the table (the mod's `app/mod.rs`); a second call is ignored.
pub fn set_spells(rows: HashMap<u32, SpellRec>) {
    let mut by_name_rank = HashMap::new();
    for (id, r) in &rows {
        // Several rows can share a name and rank (an NPC copy); keep the lowest id, the player's.
        let e = by_name_rank.entry((r.name.to_lowercase(), r.rank.clone())).or_insert(*id);
        if *id < *e {
            *e = *id;
        }
    }
    let _ = SPELLS.set(Table { rows, by_name_rank });
}

fn spell_id(lua: &Lua, v: Value, usage: &'static str) -> mlua::Result<u32> {
    match crate::script::binding_abi::is_number(lua, v) {
        Some(n) if n >= 0.0 && n.is_finite() => Ok(n as u32),
        _ => Err(mlua::Error::RuntimeError(usage.into())),
    }
}

fn field(lua: &Lua, r: &SpellRec, name: &str) -> mlua::Result<Option<Value>> {
    let int = |v: u32| Some(Value::Integer(i64::from(v)));
    Ok(match name {
        "name" => Some(Value::String(lua.create_string(&r.name)?)),
        "rank" => Some(Value::String(lua.create_string(&r.rank)?)),
        "school" => int(r.school),
        "mechanic" => int(r.mechanic),
        "attributes" => int(r.attributes),
        "attributesEx" => int(r.attributes_ex),
        "powerType" => int(r.power_type),
        "manaCost" => int(r.mana_cost),
        "rangeIndex" => int(r.range_index),
        "castingTimeIndex" => int(r.casting_time_index),
        "durationIndex" => int(r.duration_index),
        "stackAmount" => int(r.stack_amount),
        "spellFamilyName" => int(r.spell_family),
        "spellFamilyFlags" => Some(Value::Number(r.spell_family_flags as f64)),
        "recoveryTime" => int(r.recovery_ms),
        "spellIconID" => int(r.icon_id),
        "categoryRecoveryTime" => int(r.category_recovery_ms),
        _ => None,
    })
}

/// The column names [`field`] answers, for `GetSpellRec`'s whole-row table.
const FIELDS: &[&str] = &[
    "name", "rank", "school", "mechanic", "attributes", "attributesEx", "powerType", "manaCost",
    "rangeIndex", "castingTimeIndex", "durationIndex", "stackAmount", "spellFamilyName",
    "spellFamilyFlags", "recoveryTime", "categoryRecoveryTime",
];

/// A spell row, for the scripts' Rust helpers.
pub(super) fn rec(id: u32) -> Option<&'static SpellRec> {
    SPELLS.get()?.rows.get(&id)
}

static ICON_PATHS: OnceLock<HashMap<u32, String>> = OnceLock::new();

/// Seat `SpellIcon.dbc`'s paths (the mod's app half).
pub fn set_icon_paths(paths: HashMap<u32, String>) {
    let _ = ICON_PATHS.set(paths);
}

/// The path of a `SpellIcon.dbc` id.
pub(super) fn icon_path(icon_id: u32) -> Option<&'static str> {
    ICON_PATHS.get()?.get(&icon_id).map(String::as_str)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();

    // GetSpellRecField(spellId, fieldName[, copy]): one Spell.dbc column; nil for an id with no
    // row. A column this port does not carry (spellIconID, effect arrays) is nil, not a guess.
    g.set(
        "GetSpellRecField",
        lua.create_function(|lua, (id, name, _copy): (Value, Value, Option<Value>)| {
            const USAGE: &str = "Usage: GetSpellRecField(spellId, fieldName, [copy])";
            let id = spell_id(lua, id, USAGE)?;
            let name = crate::script::binding_abi::string_arg(lua, name, USAGE)?;
            let Some(r) = SPELLS.get().and_then(|t| t.rows.get(&id)) else {
                return Ok(Value::Nil);
            };
            Ok(field(lua, r, &name)?.unwrap_or(Value::Nil))
        })?,
    )?;

    // GetSpellRec(spellId[, copy]): the row as a table of the columns above.
    g.set(
        "GetSpellRec",
        lua.create_function(|lua, (id, _copy): (Value, Option<Value>)| {
            let id = spell_id(lua, id, "Usage: GetSpellRec(spellId, [copy])")?;
            let Some(r) = SPELLS.get().and_then(|t| t.rows.get(&id)) else {
                return Ok(Value::Nil);
            };
            let t = lua.create_table()?;
            for f in FIELDS {
                if let Some(v) = field(lua, r, f)? {
                    t.set(*f, v)?;
                }
            }
            Ok(Value::Table(t))
        })?,
    )?;

    // GetSpellNameAndRankForId(spellId) -> name, rank
    g.set(
        "GetSpellNameAndRankForId",
        lua.create_function(|lua, id: Value| {
            let id = spell_id(lua, id, "Usage: GetSpellNameAndRankForId(spellId)")?;
            let Some(r) = SPELLS.get().and_then(|t| t.rows.get(&id)) else {
                return Ok(MultiValue::new());
            };
            Ok(MultiValue::from_vec(vec![
                Value::String(lua.create_string(&r.name)?),
                Value::String(lua.create_string(&r.rank)?),
            ]))
        })?,
    )?;

    // __nampower_id(name, rank): the id of a spellbook row's (name, rank), for the Lua half.
    g.set(
        "__nampower_id",
        lua.create_function(|_, (name, rank): (String, Option<String>)| {
            Ok(SPELLS.get().and_then(|t| {
                t.by_name_rank
                    .get(&(name.to_lowercase(), rank.unwrap_or_default()))
                    .copied()
            }))
        })?,
    )?;
    Ok(())
}
