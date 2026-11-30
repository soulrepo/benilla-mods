//! `GetSpellInfo(spellId | name)`: name, rank, icon, castTime (ms), minRange, maxRange, spellId,
//! for any spell in the client's Spell.dbc. A name picks the highest id that carries it, which is
//! the top rank for a ranked spell.

use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Value};

/// One `Spell.dbc` row as `GetSpellInfo` answers it.
pub struct SpellRow {
    pub name: String,
    pub rank: String,
    pub icon: Option<String>,
    /// The base cast time in ms (no haste or level scaling); `None` without a cast-time row.
    pub cast_ms: Option<i32>,
    pub range: Option<(f32, f32)>,
}

struct Table {
    rows: HashMap<u32, SpellRow>,
    /// Lower-cased name to the highest id carrying it.
    by_name: HashMap<String, u32>,
}

static SPELLS: OnceLock<Table> = OnceLock::new();

/// Seat the spell table (the mod's `app/mod.rs`); a second call is ignored.
pub fn set_spells(rows: HashMap<u32, SpellRow>) {
    let mut by_name: HashMap<String, u32> = HashMap::new();
    for (id, row) in &rows {
        let e = by_name.entry(row.name.to_lowercase()).or_insert(*id);
        if *id > *e {
            *e = *id;
        }
    }
    let _ = SPELLS.set(Table { rows, by_name });
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.globals().set(
        "GetSpellInfo",
        lua.create_function(|lua, spell: Value| {
            let Some(table) = SPELLS.get() else {
                return Ok(MultiValue::new());
            };
            let id = match &spell {
                Value::String(s) => match s.to_str().ok().and_then(|t| t.parse::<u32>().ok()) {
                    Some(id) => Some(id),
                    None => s
                        .to_str()
                        .ok()
                        .and_then(|t| table.by_name.get(&t.to_lowercase()).copied()),
                },
                Value::Integer(n) => u32::try_from(*n).ok(),
                Value::Number(n) if *n >= 0.0 && n.is_finite() => Some(*n as u32),
                _ => None,
            };
            let Some((id, row)) = id.and_then(|id| table.rows.get(&id).map(|r| (id, r))) else {
                return Ok(MultiValue::new());
            };
            let s = |t: &str| lua.create_string(t).map(Value::String);
            let num = |v: Option<f64>| v.map_or(Value::Nil, Value::Number);
            Ok(MultiValue::from_vec(vec![
                s(&row.name)?,
                s(&row.rank)?,
                match &row.icon {
                    Some(icon) => s(icon)?,
                    None => Value::Nil,
                },
                num(row.cast_ms.map(f64::from)),
                num(row.range.map(|r| f64::from(r.0))),
                num(row.range.map(|r| f64::from(r.1))),
                Value::Number(f64::from(id)),
            ]))
        })?,
    )
}
