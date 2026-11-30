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
    /// `Reagent[8]`/`ReagentCount[8]`: the consumed items and counts, empty slots left out.
    pub reagents: Vec<(u32, u32)>,
    /// `Attributes`: 0x4 / 0x400 lands on the next swing, 0x40 passive.
    pub attributes: u32,
    /// `SchoolMask` as a bit (1 physical, 2 holy, ...).
    pub school_mask: u32,
    /// `PowerType` and `ManaCost` / `ManaCostPct` (percent of base mana).
    pub power: (u32, u32, u32),
    /// Applies `SPELL_AURA_MOUNTED` (78): a mount.
    pub mount: bool,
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

fn row_of(lua: &Lua, spell: &Value) -> Option<(u32, &'static SpellRow)> {
    let table = SPELLS.get()?;
    let id = match spell {
        Value::String(s) => {
            let t = s.to_str().ok()?;
            match t.parse::<u32>() {
                Ok(id) => id,
                Err(_) => *table.by_name.get(&t.to_lowercase())?,
            }
        }
        _ => {
            let n = crate::script::binding_abi::is_number(lua, spell.clone())?;
            (n >= 0.0 && n.is_finite()).then_some(n as u32)?
        }
    };
    table.rows.get(&id).map(|r| (id, r))
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    // C_Spell: the later clients' spell readers, by id or name, over Spell.dbc. Casting state and
    // cooldowns of other units are not known to this half yet: those answer nil.
    let c = lua.create_table()?;
    c.set(
        "GetSpellName",
        lua.create_function(|lua, spell: Value| Ok(row_of(lua, &spell).map(|(_, r)| r.name.clone())))?,
    )?;
    c.set(
        "GetSpellSubtext",
        lua.create_function(|lua, spell: Value| Ok(row_of(lua, &spell).map(|(_, r)| r.rank.clone())))?,
    )?;
    c.set(
        "GetSpellTexture",
        lua.create_function(|lua, spell: Value| Ok(row_of(lua, &spell).and_then(|(_, r)| r.icon.clone())))?,
    )?;
    c.set(
        "GetSpellInfo",
        lua.create_function(|lua, spell: Value| {
            let Some((id, r)) = row_of(lua, &spell) else { return Ok(None) };
            let t = lua.create_table()?;
            t.set("name", r.name.as_str())?;
            t.set("spellID", id)?;
            if let Some(icon) = &r.icon {
                t.set("iconID", icon.as_str())?;
                t.set("originalIconID", icon.as_str())?;
            }
            if let Some(ms) = r.cast_ms {
                t.set("castTime", ms)?;
            }
            if let Some((min, max)) = r.range {
                t.set("minRange", min)?;
                t.set("maxRange", max)?;
            }
            Ok(Some(t))
        })?,
    )?;
    // GetSpellPowerCost(spell) -> { { type, name, cost, minCost, costPercent, ... } }
    c.set(
        "GetSpellPowerCost",
        lua.create_function(|lua, spell: Value| {
            let Some((_, r)) = row_of(lua, &spell) else { return Ok(None) };
            let (kind, cost, pct) = r.power;
            let t = lua.create_table()?;
            if cost > 0 || pct > 0 {
                let e = lua.create_table()?;
                e.set("type", kind)?;
                e.set("name", ["MANA", "RAGE", "FOCUS", "ENERGY", "HAPPINESS"].get(kind as usize).copied().unwrap_or("MANA"))?;
                e.set("cost", cost)?;
                e.set("minCost", cost)?;
                e.set("costPercent", pct)?;
                e.set("costPerSec", 0)?;
                e.set("hasRequiredAura", false)?;
                e.set("requiredAuraID", 0)?;
                t.raw_set(1, e)?;
            }
            Ok(Some(t))
        })?,
    )?;
    c.set(
        "IsMountSpell",
        lua.create_function(|lua, spell: Value| Ok(row_of(lua, &spell).is_some_and(|(_, r)| r.mount)))?,
    )?;
    c.set(
        "IsNextMeleeSpell",
        lua.create_function(|lua, spell: Value| {
            Ok(row_of(lua, &spell).is_some_and(|(_, r)| r.attributes & (0x4 | 0x400) != 0))
        })?,
    )?;
    c.set(
        "IsSpellPassive",
        lua.create_function(|lua, spell: Value| {
            Ok(row_of(lua, &spell).is_some_and(|(_, r)| r.attributes & 0x40 != 0))
        })?,
    )?;
    c.set(
        "GetSpellSchool",
        lua.create_function(|lua, spell: Value| Ok(row_of(lua, &spell).map(|(_, r)| r.school_mask)))?,
    )?;
    // GetSpellReagents(spell) -> { { itemID, quantity }, ... }, nil for an unknown spell.
    c.set(
        "GetSpellReagents",
        lua.create_function(|lua, spell: Value| {
            let Some((_, r)) = row_of(lua, &spell) else { return Ok(None) };
            let t = lua.create_table()?;
            for (i, &(item, count)) in r.reagents.iter().enumerate() {
                let e = lua.create_table()?;
                e.set("itemID", item)?;
                e.set("quantity", count)?;
                t.raw_set(i + 1, e)?;
            }
            Ok(Some(t))
        })?,
    )?;
    lua.globals().set("C_Spell", c)?;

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
