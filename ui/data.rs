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

/// `lua_isnumber`: a number, or a string that reads as one.
fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        Value::String(s) => s.to_str().ok()?.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn as_u32(n: f64) -> u32 {
    (n as i64) as u32
}

#[allow(dead_code)]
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
        lua.create_function(|lua, args: MultiValue| {
            let id = number(args.front()).ok_or_else(|| mlua::Error::runtime("Usage: GetItemStats(itemId, [copy])"))?;
            let Some(rec) = with_item(lua, as_u32(id), |r| r.clone()) else { return Ok(None) };
            let t = lua.create_table()?;
            for (k, v) in &rec {
                put(lua, &t, k, v)?;
            }
            Ok(Some(t))
        })?,
    )?;
    g.set(
        "GetItemStatsField",
        lua.create_function(|lua, args: MultiValue| {
            const USAGE: &str = "Usage: GetItemStatsField(itemId, fieldName, [copy])";
            let a: Vec<Value> = args.into_iter().collect();
            let id = number(a.first()).ok_or_else(|| mlua::Error::runtime(USAGE))?;
            let name = match a.get(1) {
                Some(Value::String(s)) => s.to_string_lossy().to_string(),
                Some(Value::Integer(i)) => i.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                _ => return Err(mlua::Error::runtime(USAGE)),
            };
            match with_item(lua, as_u32(id), |r| r.get(name.as_str()).cloned()) {
                None => Ok(Value::Nil),
                Some(None) => Err(mlua::Error::runtime("Unknown field name")),
                Some(Some(v)) => field_value(lua, &v),
            }
        })?,
    )?;
    g.set(
        "GetItemLevel",
        lua.create_function(|lua, args: MultiValue| {
            let id = number(args.front()).ok_or_else(|| mlua::Error::runtime("Usage: GetItemLevel(itemId)"))?;
            match with_item(lua, as_u32(id), |r| match r.get("itemLevel") {
                Some(Field::Int(i)) => *i,
                _ => 0,
            }) {
                Some(level) => Ok(level),
                None => Err(mlua::Error::runtime("Item not found in DBCache")),
            }
        })?,
    )?;
    g.set(
        "GetItemIconTexture",
        lua.create_function(|_, args: MultiValue| {
            let id = number(args.front())
                .ok_or_else(|| mlua::Error::runtime("Usage: GetItemIconTexture(displayInfoId)"))?;
            let path = DISPLAY_ICONS.get().and_then(|m| m.get(&as_u32(id))).cloned();
            Ok(path.filter(|p| !p.is_empty() && !p.contains("QuestionMark")))
        })?,
    )?;
    // GetSpellModifiers(spellId, type) -> flat, percent, any
    g.set(
        "GetSpellModifiers",
        lua.create_function(|_, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let (Some(id), Some(op)) = (number(a.first()), number(a.get(1))) else {
                return Err(mlua::Error::runtime("Usage: GetSpellModifiers(spellId, modifierType) - modifierType: 0=DAMAGE, 1=DURATION, 2=THREAT, 3=ATTACK_POWER, 4=CHARGES, 5=RANGE, 6=RADIUS, 7=CRITICAL_CHANCE, 8=ALL_EFFECTS, 9=NOT_LOSE_CASTING_TIME, 10=CASTING_TIME, 11=COOLDOWN, 12=SPEED, 14=COST, 15=CRIT_DAMAGE_BONUS, 16=RESIST_MISS_CHANCE, 17=JUMP_TARGETS, 18=CHANCE_OF_SUCCESS, 19=ACTIVATION_TIME, 20=EFFECT_PAST_FIRST, 21=CASTING_TIME_OLD, 22=DOT, 23=HASTE, 24=SPELL_BONUS_DAMAGE, 27=MULTIPLE_VALUE, 28=RESIST_DISPEL_CHANCE"));
            };
            let op = op as i64;
            if !(0..29).contains(&op) {
                return Err(mlua::Error::runtime("Invalid modifier type. Must be between 0 and 28."));
            }
            let id = as_u32(id);
            if super::spell::raw_col(id, 0).is_none() {
                return Err(mlua::Error::runtime("Invalid spell id"));
            }
            // Spell_C_GetSpellModifierValues hands back the percent as a multiplier of 100; nampower
            // takes 100 off it when there is a flat part too, or for type 9.
            let (flat, pct) = modifiers(id, op as usize).unwrap_or((0, 0));
            let mut pct = 100 + pct;
            if (flat != 0 || op == 9) && pct >= 100 {
                pct -= 100;
            }
            Ok((flat, pct, i64::from(flat != 0 || pct != 100)))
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
        lua.create_function(|lua, args: MultiValue| {
            let index = number(args.front()).ok_or_else(|| mlua::Error::runtime("Usage: GetSpellRangeData(rangeIndex)"))?;
            let Some((min, max, flags, name)) =
                RANGES.get().and_then(|m| m.get(&as_u32(index))).cloned()
            else {
                return Ok(MultiValue::from_vec(vec![Value::Nil]));
            };
            Ok(MultiValue::from_vec(vec![
                Value::Number(f64::from(min)),
                Value::Number(f64::from(max)),
                Value::Integer(i64::from(flags)),
                Value::String(lua.create_string(&name)?),
            ]))
        })?,
    )?;
    Ok(())
}

/// The modifier applier, flat then percent, for the app half (AURA_CAST durations).
pub fn apply_mod(id: u32, op: usize, value: f64) -> f64 {
    match modifiers(id, op) {
        Some((f, p)) => ((value + f64::from(f)) * f64::from((p + 100).max(0)) / 100.0).trunc(),
        None => value,
    }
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
