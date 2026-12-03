//! nampower's `GetUnitData(unit[, copy])` and `GetUnitField(unit, field[, copy])`
//! (UNIT_FIELDS.md): a unit's 1.12 descriptor, `UNIT_FIELD_CHARM` (0x06) to
//! `UNIT_FIELD_POWER_COST_MULTIPLIER` (0xB4), by nampower's names. The app half publishes the raw
//! descriptors of the units in view.

use std::collections::HashMap;
use std::sync::RwLock;

use mlua::{Lua, Table, Value};

/// Raw descriptors by guid, words 0..0xBC.
pub static UNITS: RwLock<Option<HashMap<u64, Vec<u32>>>> = RwLock::new(None);

#[derive(Clone, Copy)]
enum Kind {
    Guid,
    U32,
    F32,
    U32s(usize),
    Bytes(usize),
    F32s(usize),
}

const FIELDS: &[(&str, u16, Kind)] = &[
    ("charm", 0x06, Kind::Guid),
    ("summon", 0x08, Kind::Guid),
    ("charmedBy", 0x0A, Kind::Guid),
    ("summonedBy", 0x0C, Kind::Guid),
    ("createdBy", 0x0E, Kind::Guid),
    ("target", 0x10, Kind::Guid),
    ("persuaded", 0x12, Kind::Guid),
    ("channelObject", 0x14, Kind::Guid),
    ("health", 0x16, Kind::U32),
    ("power1", 0x17, Kind::U32),
    ("power2", 0x18, Kind::U32),
    ("power3", 0x19, Kind::U32),
    ("power4", 0x1A, Kind::U32),
    ("power5", 0x1B, Kind::U32),
    ("maxHealth", 0x1C, Kind::U32),
    ("maxPower1", 0x1D, Kind::U32),
    ("maxPower2", 0x1E, Kind::U32),
    ("maxPower3", 0x1F, Kind::U32),
    ("maxPower4", 0x20, Kind::U32),
    ("maxPower5", 0x21, Kind::U32),
    ("level", 0x22, Kind::U32),
    ("factionTemplate", 0x23, Kind::U32),
    ("bytes0", 0x24, Kind::U32),
    ("virtualItemDisplay", 0x25, Kind::U32s(3)),
    ("virtualItemInfo", 0x28, Kind::U32s(6)),
    ("flags", 0x2E, Kind::U32),
    ("aura", 0x2F, Kind::U32s(48)),
    ("auraFlags", 0x5F, Kind::U32s(6)),
    ("auraLevels", 0x65, Kind::Bytes(48)),
    ("auraApplications", 0x71, Kind::Bytes(48)),
    ("auraState", 0x7D, Kind::U32),
    ("baseAttackTime", 0x7E, Kind::U32),
    ("offhandAttackTime", 0x7F, Kind::U32),
    ("rangedAttackTime", 0x80, Kind::U32),
    ("boundingRadius", 0x81, Kind::F32),
    ("combatReach", 0x82, Kind::F32),
    ("displayId", 0x83, Kind::U32),
    ("nativeDisplayId", 0x84, Kind::U32),
    ("mountDisplayId", 0x85, Kind::U32),
    ("minDamage", 0x86, Kind::F32),
    ("maxDamage", 0x87, Kind::F32),
    ("minOffhandDamage", 0x88, Kind::F32),
    ("maxOffhandDamage", 0x89, Kind::F32),
    ("bytes1", 0x8A, Kind::U32),
    ("petNumber", 0x8B, Kind::U32),
    ("petNameTimestamp", 0x8C, Kind::U32),
    ("petExperience", 0x8D, Kind::U32),
    ("petNextLevelExp", 0x8E, Kind::U32),
    ("dynamicFlags", 0x8F, Kind::U32),
    ("channelSpell", 0x90, Kind::U32),
    ("modCastSpeed", 0x91, Kind::F32),
    ("createdBySpell", 0x92, Kind::U32),
    ("npcFlags", 0x93, Kind::U32),
    ("npcEmoteState", 0x94, Kind::U32),
    ("trainingPoints", 0x95, Kind::U32),
    ("stat0", 0x96, Kind::U32),
    ("stat1", 0x97, Kind::U32),
    ("stat2", 0x98, Kind::U32),
    ("stat3", 0x99, Kind::U32),
    ("stat4", 0x9A, Kind::U32),
    ("resistances", 0x9B, Kind::U32s(7)),
    ("baseMana", 0xA2, Kind::U32),
    ("baseHealth", 0xA3, Kind::U32),
    ("bytes2", 0xA4, Kind::U32),
    ("attackPower", 0xA5, Kind::U32),
    ("attackPowerMods", 0xA6, Kind::U32),
    ("attackPowerMultiplier", 0xA7, Kind::F32),
    ("rangedAttackPower", 0xA8, Kind::U32),
    ("rangedAttackPowerMods", 0xA9, Kind::U32),
    ("rangedAttackPowerMultiplier", 0xAA, Kind::F32),
    ("minRangedDamage", 0xAB, Kind::F32),
    ("maxRangedDamage", 0xAC, Kind::F32),
    ("powerCostModifier", 0xAD, Kind::U32s(7)),
    ("powerCostMultiplier", 0xB4, Kind::F32s(7)),
];

fn value(lua: &Lua, words: &[u32], at: u16, kind: Kind) -> mlua::Result<Value> {
    let w = |i: usize| words.get(usize::from(at) + i).copied().unwrap_or(0);
    Ok(match kind {
        Kind::Guid => {
            let g = u64::from(w(0)) | (u64::from(w(1)) << 32);
            Value::String(lua.create_string(format!("0x{g:016X}"))?)
        }
        Kind::U32 => Value::Integer(i64::from(w(0))),
        Kind::F32 => Value::Number(f64::from(f32::from_bits(w(0)))),
        Kind::U32s(n) => {
            let t = lua.create_table()?;
            for i in 0..n {
                t.raw_set(i + 1, i64::from(w(i)))?;
            }
            Value::Table(t)
        }
        Kind::F32s(n) => {
            let t = lua.create_table()?;
            for i in 0..n {
                t.raw_set(i + 1, f64::from(f32::from_bits(w(i))))?;
            }
            Value::Table(t)
        }
        Kind::Bytes(n) => {
            let t = lua.create_table()?;
            for i in 0..n {
                t.raw_set(i + 1, i64::from((w(i / 4) >> ((i % 4) * 8)) & 0xFF))?;
            }
            Value::Table(t)
        }
    })
}

fn words_of(lua: &Lua, token: &str) -> mlua::Result<Option<Vec<u32>>> {
    let guid = if let Some(hex) = token.strip_prefix("0x").or_else(|| token.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
        crate::script::unit::guid_of(lua, &model, token).ok().flatten()
    };
    let Some(guid) = guid else { return Ok(None) };
    Ok(UNITS.read().ok().and_then(|m| m.as_ref()?.get(&guid).cloned()))
}

/// `GetUnitField`'s answer for a field this table names; `None` for an unknown name.
pub(super) fn field(lua: &Lua, token: &str, name: &str) -> mlua::Result<Option<Value>> {
    let Some(&(_, at, kind)) = FIELDS.iter().find(|(n, _, _)| *n == name) else { return Ok(None) };
    Ok(Some(match words_of(lua, token)? {
        Some(words) => value(lua, &words, at, kind)?,
        None => Value::Nil,
    }))
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.globals().set(
        "GetUnitData",
        lua.create_function(|lua, args: mlua::MultiValue| {
            let token = match args.front() {
                Some(Value::String(s)) => s.to_string_lossy().to_string(),
                Some(Value::Integer(i)) => i.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                _ => return Err(mlua::Error::runtime("Usage: GetUnitData(unitToken, [copy]) - unitToken can be 'player', 'target', 'pet', etc., or a GUID string")),
            };
            let Some(words) = words_of(lua, &token)? else { return Ok(None::<Table>) };
            let t = lua.create_table()?;
            for (name, at, kind) in FIELDS {
                t.set(*name, value(lua, &words, *at, *kind)?)?;
            }
            Ok(Some(t))
        })?,
    )?;
    Ok(())
}
