//! `C_UnitAuras.UnitAura(unit, index[, filter])` and `GetAuraDataByIndex`: the later clients'
//! aura readers, over benilla's live aura list (name, icon, count, type, duration, expiry, spell
//! id). `filter` "HARMFUL" walks the debuffs, anything else the buffs.

use mlua::{Lua, MultiValue, Value};

use crate::script::aura::AuraState;
use crate::script::Model;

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
            let t = lua.create_table()?;
            if let Some(n) = &a.name {
                t.set("name", n.as_str())?;
            }
            if let Some(i) = &a.icon {
                t.set("icon", i.as_str())?;
            }
            t.set("applications", a.count)?;
            if let Some(d) = &a.debuff_type {
                t.set("dispelName", d.as_str())?;
            }
            t.set("duration", a.duration)?;
            t.set("expirationTime", a.expiration_time)?;
            t.set("spellId", a.spell_id)?;
            t.set("isHelpful", a.helpful)?;
            t.set("isHarmful", !a.helpful)?;
            Ok(Some(t))
        })?,
    )?;
    lua.globals().set("C_UnitAuras", ns)?;
    Ok(())
}
