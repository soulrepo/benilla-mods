//! nampower's data readers that need the app's tables: `GetItemStats` / `GetItemStatsField` /
//! `GetItemLevel` / `GetItemIconTexture` (the item records the client has cached, and
//! `ItemDisplayInfo.dbc`'s icons), `GetSpellModifiers` (the player's spell modifier tables),
//! `GetSpellPower` (the player's mod damage done), `GetSpellRangeData` (`SpellRange.dbc`).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};

use mlua::{Lua, MultiValue, Table, Value};

/// One field of an item record.
#[derive(Clone, Debug)]
pub enum Field {
    Int(i64),
    Num(f64),
    Str(String),
    Arr(Vec<f64>),
}

/// The item records the client has cached, by entry, as nampower names their fields.
pub static ITEMS: RwLock<Option<HashMap<u32, HashMap<&'static str, Field>>>> = RwLock::new(None);
/// `ItemDisplayInfo.dbc` id to its inventory icon path.
pub static DISPLAY_ICONS: OnceLock<HashMap<u32, String>> = OnceLock::new();
/// `SpellRange.dbc` index to (min, max, flags, name).
pub static RANGES: OnceLock<HashMap<u32, (f32, f32, u32, String)>> = OnceLock::new();
/// The player's spell modifier tables: flat, pct (bit-major, `ops` a bit), class family.
pub static MODS: Mutex<Option<(Vec<i32>, Vec<i32>, u32, usize)>> = Mutex::new(None);
/// The player's mod damage done, positive and negative, per school.
pub static SPELL_POWER: Mutex<Option<([i64; 7], [i64; 7])>> = Mutex::new(None);

fn put(lua: &Lua, t: &Table, k: &str, v: &Field) -> mlua::Result<()> {
    match v {
        Field::Int(i) => t.set(k, *i),
        Field::Num(n) => t.set(k, *n),
        Field::Str(s) => t.set(k, lua.create_string(s)?),
        Field::Arr(a) => {
            let arr = lua.create_table()?;
            for (i, x) in a.iter().enumerate() {
                arr.raw_set(i + 1, *x)?;
            }
            t.set(k, arr)
        }
    }
}

fn field_value(lua: &Lua, v: &Field) -> mlua::Result<Value> {
    Ok(match v {
        Field::Int(i) => Value::Integer(*i),
        Field::Num(n) => Value::Number(*n),
        Field::Str(s) => Value::String(lua.create_string(s)?),
        Field::Arr(a) => {
            let arr = lua.create_table()?;
            for (i, x) in a.iter().enumerate() {
                arr.raw_set(i + 1, *x)?;
            }
            Value::Table(arr)
        }
    })
}

fn item_id(lua: &Lua, v: Value) -> Option<u32> {
    crate::script::binding_abi::is_number(lua, v).filter(|n| *n > 0.0).map(|n| n as u32)
}

/// The record, asking for it as `GetItemInfo` does when the client has not cached it.
fn with_item<T>(lua: &Lua, id: u32, f: impl FnOnce(&HashMap<&'static str, Field>) -> T) -> Option<T> {
    let hit = ITEMS.read().ok()?.as_ref()?.get(&id).map(f);
    if hit.is_none() {
        let mut model = lua.app_data_mut::<crate::script::Model>().expect("model app_data");
        model.item_stat_reads.insert(id);
    }
    hit
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "GetItemStats",
        lua.create_function(|lua, (id, _copy): (Value, Option<Value>)| {
            let Some(id) = item_id(lua, id) else { return Ok(None) };
            let Some(rec) = with_item(lua, id, |r| r.clone()) else { return Ok(None) };
            let t = lua.create_table()?;
            for (k, v) in &rec {
                put(lua, &t, k, v)?;
            }
            Ok(Some(t))
        })?,
    )?;
    g.set(
        "GetItemStatsField",
        lua.create_function(|lua, (id, name, _copy): (Value, String, Option<Value>)| {
            let Some(id) = item_id(lua, id) else { return Ok(Value::Nil) };
            match with_item(lua, id, |r| r.get(name.as_str()).cloned()) {
                None => Ok(Value::Nil),
                Some(None) => Err(mlua::Error::runtime(format!("GetItemStatsField: unknown field {name}"))),
                Some(Some(v)) => field_value(lua, &v),
            }
        })?,
    )?;
    g.set(
        "GetItemLevel",
        lua.create_function(|lua, id: Value| {
            let Some(id) = item_id(lua, id) else {
                return Err(mlua::Error::runtime("GetItemLevel: invalid item id"));
            };
            Ok(with_item(lua, id, |r| match r.get("itemLevel") {
                Some(Field::Int(i)) => *i,
                _ => 0,
            }))
        })?,
    )?;
    g.set(
        "GetItemIconTexture",
        lua.create_function(|_, id: u32| {
            let path = DISPLAY_ICONS.get().and_then(|m| m.get(&id)).cloned();
            Ok(path.filter(|p| !p.to_ascii_lowercase().ends_with("inv_misc_questionmark")))
        })?,
    )?;
    // GetSpellModifiers(spellId, type) -> flat, percent, any
    g.set(
        "GetSpellModifiers",
        lua.create_function(|_, (id, op): (u32, usize)| {
            Ok(modifiers(id, op).map_or((0, 0, 0), |(f, p)| (f, p, 1)))
        })?,
    )?;
    // __nampower_mod_apply(spellId, op, value): the modifier applier (flat, then percent).
    g.set(
        "__nampower_mod_apply",
        lua.create_function(|_, (id, op, value): (u32, usize, f64)| {
            Ok(match modifiers(id, op) {
                Some((f, p)) => ((value + f64::from(f)) * f64::from((p + 100).max(0)) / 100.0).trunc(),
                None => value,
            })
        })?,
    )?;
    g.set(
        "GetSpellPower",
        lua.create_function(|_, mode: Option<String>| {
            let Some((pos, neg)) = SPELL_POWER.lock().ok().and_then(|p| *p) else {
                return Ok(MultiValue::new());
            };
            let vals: Vec<Value> = (0..7)
                .map(|i| {
                    Value::Integer(match mode.as_deref() {
                        Some("positive") => pos[i],
                        Some("negative") => neg[i],
                        _ => pos[i] - neg[i],
                    })
                })
                .collect();
            Ok(MultiValue::from_vec(vals))
        })?,
    )?;
    g.set(
        "GetSpellRangeData",
        lua.create_function(|lua, index: u32| {
            let Some((min, max, flags, name)) = RANGES.get().and_then(|m| m.get(&index)).cloned() else {
                return Ok(MultiValue::new());
            };
            Ok(MultiValue::from_vec(vec![
                Value::Number(f64::from(min)),
                Value::Number(f64::from(max)),
                Value::Integer(i64::from(flags & 1)),
                Value::String(lua.create_string(&name)?),
            ]))
        })?,
    )?;
    Ok(())
}

/// `GetSpellModifiers 0x6e6b30` over the published tables: the family gates, then the flat and
/// percent sums of every family-flag bit for `op`.
pub(super) fn modifiers(id: u32, op: usize) -> Option<(i32, i32)> {
    let r = super::spell::rec(id)?;
    let guard = MODS.lock().ok()?;
    let (flat, pct, family, ops) = guard.as_ref()?;
    if r.spell_family == 0 || r.spell_family != *family || r.attributes_ex3 & 0x2000_0000 != 0 || op >= *ops {
        return None;
    }
    let (mut f, mut p) = (0i32, 0i32);
    for bit in 0..64usize {
        if r.spell_family_flags >> bit & 1 == 0 {
            continue;
        }
        let cell = bit * ops + op;
        f = f.wrapping_add(flat.get(cell).copied().unwrap_or(0));
        p = p.wrapping_add(pct.get(cell).copied().unwrap_or(0));
    }
    (f != 0 || p != 0).then_some((f, p))
}
