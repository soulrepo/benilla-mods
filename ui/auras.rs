//! `C_UnitAuras.UnitAura(unit, index[, filter])` and `GetAuraDataByIndex`: the later clients'
//! aura readers, over benilla's live aura list (name, icon, count, type, duration, expiry, spell
//! id). `filter` "HARMFUL" walks the debuffs, anything else the buffs.

use mlua::{Lua, MultiValue, Value};

use crate::script::aura::AuraState;
use crate::script::Model;

/// The player's own auras carry no timing in the list (the getters ask the host by slot): their
/// expiry is the host's, and their duration the time left when that expiry was first seen, kept
/// per slot until a refresh moves the expiry.
static PLAYER_DURATIONS: std::sync::Mutex<Vec<(u8, u32, f64, f64)>> = std::sync::Mutex::new(Vec::new());

fn fill_player_timing(lua: &Lua, guid: u64, a: &mut AuraState) {
    let me = lua.app_data_ref::<Model>().expect("model app_data").unit_guids.player;
    if guid != me || a.duration > 0.0 {
        return;
    }
    let expiry = crate::script::aura::expiry_of(lua, a);
    if expiry <= 0.0 {
        return;
    }
    let now = crate::script::clock::now(lua);
    let Ok(mut known) = PLAYER_DURATIONS.lock() else { return };
    let duration = match known.iter_mut().find(|k| k.0 == a.slot && k.1 == a.spell_id) {
        Some(k) if (k.2 - expiry).abs() < 0.5 => k.3,
        Some(k) => {
            *k = (a.slot, a.spell_id, expiry, (expiry - now).max(0.0));
            k.3
        }
        None => {
            known.retain(|k| k.0 != a.slot);
            let d = (expiry - now).max(0.0);
            known.push((a.slot, a.spell_id, expiry, d));
            d
        }
    };
    a.duration = duration;
    a.expiration_time = expiry;
}

fn nth_aura(lua: &Lua, token: &str, index: usize, harmful: bool) -> mlua::Result<Option<AuraState>> {
    let guid = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        crate::script::unit::guid_of(lua, &model, token)?
    };
    let Some(guid) = guid else { return Ok(None) };
    let mut out = None;
    crate::script::aura::read_auras_of(lua, Some(guid), |list| {
        let Some(list) = list else { return };
        let mut left = index;
        list.find(&mut |a| {
            if a.helpful() == harmful || a.vision_hidden() {
                return false;
            }
            left -= 1;
            if left == 0 {
                out = Some(a.state());
                return true;
            }
            false
        });
    });
    if let Some(a) = out.as_mut() {
        fill_player_timing(lua, guid, a);
    }
    Ok(out)
}

fn harmful(filter: &Option<String>) -> bool {
    filter.as_deref().is_some_and(|f| f.to_ascii_uppercase().contains("HARMFUL"))
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let ns: mlua::Table = match lua.globals().get::<Value>("C_UnitAuras")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    ns.set(
        "UnitAura",
        lua.create_function(|lua, (token, index, filter): (String, Option<f64>, Option<String>)| {
            let index = index.unwrap_or(0.0).max(0.0) as usize;
            if index == 0 {
                return Ok(MultiValue::new());
            }
            let Some(a) = nth_aura(lua, &token, index, harmful(&filter))? else {
                return Ok(MultiValue::new());
            };
            let s = |t: &Option<String>| -> mlua::Result<Value> {
                Ok(match t {
                    Some(t) => Value::String(lua.create_string(t)?),
                    None => Value::Nil,
                })
            };
            Ok(MultiValue::from_vec(vec![
                s(&a.name)?,
                s(&a.icon)?,
                Value::Integer(i64::from(a.count)),
                s(&a.debuff_type)?,
                Value::Number(a.duration),
                Value::Number(a.expiration_time),
                Value::Nil,
                Value::Nil,
                Value::Nil,
                Value::Integer(i64::from(a.spell_id)),
            ]))
        })?,
    )?;
    ns.set(
        "GetAuraDataByIndex",
        lua.create_function(|lua, (token, index, filter): (String, Option<f64>, Option<String>)| {
            let index = index.unwrap_or(0.0).max(0.0) as usize;
            if index == 0 {
                return Ok(None);
            }
            let Some(a) = nth_aura(lua, &token, index, harmful(&filter))? else {
                return Ok(None);
            };
            Ok(Some(aura_table(lua, &a)?))
        })?,
    )?;
    install_slots(lua, &ns)?;
    lua.globals().set("C_UnitAuras", ns)?;
    Ok(())
}

// ── Slots ────────────────────────────────────────────────────────────────────────────────────
// A slot and an auraInstanceID are both the aura's descriptor slot + 1 (buffs 1-32, debuffs
// 33-48): stable while the aura stays, and the same under every filter.

fn auras_of(lua: &Lua, token: &str) -> mlua::Result<Vec<AuraState>> {
    let guid = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        crate::script::unit::guid_of(lua, &model, token)?
    };
    let Some(guid) = guid else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    crate::script::aura::read_auras_of(lua, Some(guid), |list| {
        let Some(list) = list else { return };
        list.find(&mut |a| {
            if !a.vision_hidden() {
                out.push(a.state());
            }
            false
        });
    });
    for a in &mut out {
        fill_player_timing(lua, guid, a);
    }
    Ok(out)
}

/// A filter string: "HELPFUL" (the default) or "HARMFUL", with "|CANCELABLE" or
/// "|NOT_CANCELABLE". "PLAYER" and "RAID" keep everything: the caster is not known here.
struct Filter {
    harmful: bool,
    cancelable: Option<bool>,
}

fn filter_of(v: &Value) -> Filter {
    let f = match v {
        Value::String(s) => s.to_str().map(|s| s.to_ascii_uppercase()).unwrap_or_default(),
        _ => String::new(),
    };
    let words: Vec<&str> = f.split(|c: char| c == '|' || c == ' ').collect();
    Filter {
        harmful: words.contains(&"HARMFUL"),
        cancelable: if words.contains(&"NOT_CANCELABLE") {
            Some(false)
        } else if words.contains(&"CANCELABLE") {
            Some(true)
        } else {
            None
        },
    }
}

fn passes(a: &AuraState, f: &Filter) -> bool {
    a.helpful != f.harmful && f.cancelable.is_none_or(|c| a.cancelable == c)
}

fn id_of(a: &AuraState) -> i64 {
    i64::from(a.slot) + 1
}

fn num(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(i) => Some(*i),
        Value::Number(n) => Some(*n as i64),
        _ => None,
    }
}

fn by_id(lua: &Lua, token: &str, id: &Value) -> mlua::Result<Option<AuraState>> {
    let Some(id) = num(id) else { return Ok(None) };
    Ok(auras_of(lua, token)?.into_iter().find(|a| id_of(a) == id))
}

fn opt_str(lua: &Lua, t: &Option<String>) -> mlua::Result<Value> {
    Ok(match t {
        Some(t) => Value::String(lua.create_string(t)?),
        None => Value::Nil,
    })
}

/// The aura as `GetAuraData*` answers it.
fn aura_table(lua: &Lua, a: &AuraState) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    t.set("name", opt_str(lua, &a.name)?)?;
    t.set("icon", opt_str(lua, &a.icon)?)?;
    t.set("applications", a.count)?;
    t.set("dispelName", opt_str(lua, &a.debuff_type)?)?;
    t.set("duration", a.duration)?;
    t.set("expirationTime", a.expiration_time)?;
    t.set("spellId", a.spell_id)?;
    t.set("auraInstanceID", id_of(a))?;
    t.set("isHelpful", a.helpful)?;
    t.set("isHarmful", !a.helpful)?;
    t.set("isStealable", false)?;
    t.set("isBossAura", false)?;
    t.set("isFromPlayerOrPlayerPet", false)?;
    t.set("isRaid", a.raid_listed)?;
    t.set("nameplateShowAll", false)?;
    t.set("nameplateShowPersonal", false)?;
    t.set("canApplyAura", false)?;
    t.set("timeMod", 1)?;
    t.set("charges", 0)?;
    t.set("maxCharges", 0)?;
    t.set("points", lua.create_table()?)?;
    Ok(t)
}

/// The aura as `UnitAuraBySlot` answers it: `UnitAura`'s later-client order, the 16th the
/// auraInstanceID.
fn aura_values(lua: &Lua, a: &AuraState) -> mlua::Result<MultiValue> {
    Ok(MultiValue::from_vec(vec![
        opt_str(lua, &a.name)?,
        opt_str(lua, &a.icon)?,
        Value::Integer(i64::from(a.count)),
        opt_str(lua, &a.debuff_type)?,
        Value::Number(a.duration),
        Value::Number(a.expiration_time),
        Value::Nil,
        Value::Boolean(false),
        Value::Boolean(false),
        Value::Integer(i64::from(a.spell_id)),
        Value::Boolean(false),
        Value::Boolean(false),
        Value::Boolean(false),
        Value::Boolean(false),
        Value::Number(1.0),
        Value::Integer(id_of(a)),
    ]))
}

fn install_slots(lua: &Lua, ns: &mlua::Table) -> mlua::Result<()> {
    // GetAuraSlots(unit, filter [, maxSlots [, token [, buf]]]) -> token, slot...; with a table
    // as the 5th argument the slots fill it and the second return is their count.
    ns.set(
        "GetAuraSlots",
        lua.create_function(|lua, args: MultiValue| {
            let a: Vec<Value> = args.into_iter().collect();
            let token = match a.first() {
                Some(Value::String(s)) => s.to_str()?.to_string(),
                _ => return Err(mlua::Error::runtime("Usage: C_UnitAuras.GetAuraSlots(unit, filter [, maxSlots, continuationToken])")),
            };
            let filter = filter_of(a.get(1).unwrap_or(&Value::Nil));
            let max = a.get(2).and_then(num).filter(|m| *m > 0).map_or(usize::MAX, |m| m as usize);
            let slots: Vec<i64> = auras_of(lua, &token)?
                .iter()
                .filter(|x| passes(x, &filter))
                .map(id_of)
                .take(max)
                .collect();
            if let Some(Value::Table(buf)) = a.get(4) {
                for (i, s) in slots.iter().enumerate() {
                    buf.raw_set(i + 1, *s)?;
                }
                let mut i = slots.len() + 1;
                while !buf.raw_get::<Value>(i)?.is_nil() {
                    buf.raw_set(i, Value::Nil)?;
                    i += 1;
                }
                return Ok(MultiValue::from_vec(vec![Value::Nil, Value::Integer(slots.len() as i64)]));
            }
            let mut out = vec![Value::Nil];
            out.extend(slots.into_iter().map(Value::Integer));
            Ok(MultiValue::from_vec(out))
        })?,
    )?;
    ns.set(
        "GetAuraDataBySlot",
        lua.create_function(|lua, (token, slot): (String, Value)| {
            by_id(lua, &token, &slot)?.map(|a| aura_table(lua, &a)).transpose()
        })?,
    )?;
    ns.set(
        "GetAuraDataByAuraInstanceID",
        lua.create_function(|lua, (token, id): (String, Value)| {
            by_id(lua, &token, &id)?.map(|a| aura_table(lua, &a)).transpose()
        })?,
    )?;
    ns.set(
        "UnitAuraBySlot",
        lua.create_function(|lua, (token, slot): (String, Value)| match by_id(lua, &token, &slot)? {
            Some(a) => aura_values(lua, &a),
            None => Ok(MultiValue::new()),
        })?,
    )?;
    // GetAuraDataBySpellName(unit, name [, filter]): the first aura of that name; with no filter
    // either half.
    ns.set(
        "GetAuraDataBySpellName",
        lua.create_function(|lua, (token, name, filter): (String, String, Value)| {
            let f = (!filter.is_nil()).then(|| filter_of(&filter));
            let found = auras_of(lua, &token)?.into_iter().find(|a| {
                a.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&name))
                    && f.as_ref().is_none_or(|f| passes(a, f))
            });
            found.map(|a| aura_table(lua, &a)).transpose()
        })?,
    )?;
    ns.set(
        "IsAuraFilteredOutByInstanceID",
        lua.create_function(|lua, (token, id, filter): (String, Value, Value)| {
            let f = filter_of(&filter);
            Ok(by_id(lua, &token, &id)?.is_none_or(|a| !passes(&a, &f)))
        })?,
    )?;
    Ok(())
}
