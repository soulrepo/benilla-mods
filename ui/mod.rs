//! nampower (<https://github.com/Emyrk/nampower>) for benilla-octo, built from what the installed
//! addons call. grom's benilla-octo `script/compat/nampower.rs` is the reference.
//!
//! `GetNampowerVersion` is deliberately not defined yet: addons gate whole features on it (pfUI's
//! debuff tracking at 3.0, DoiteAuras at 4.1.3, SuperCleveRoidMacros per function), and claiming
//! a version turns those on before the events and spell queue they need exist here.

pub mod data;
pub mod files;
pub mod scripts;
pub mod spell;
pub mod unitdata;

use mlua::{Lua, Value};

use crate::script::Model;

const CHUNKS: &[(&str, &str)] = &[
    ("book.lua", include_str!("lua/book.lua")),
    ("scripts.lua", include_str!("lua/scripts.lua")),
];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    crate::script::glue::octo_add_events(&[
        "SPELL_START_SELF", "SPELL_START_OTHER", "SPELL_GO_SELF", "SPELL_GO_OTHER",
        "SPELL_FAILED_OTHER", "SPELL_DELAYED_SELF", "SPELL_DELAYED_OTHER",
        "BUFF_ADDED_SELF", "BUFF_ADDED_OTHER", "BUFF_REMOVED_SELF", "BUFF_REMOVED_OTHER",
        "DEBUFF_ADDED_SELF", "DEBUFF_ADDED_OTHER", "DEBUFF_REMOVED_SELF", "DEBUFF_REMOVED_OTHER",
        "AURA_CAST_ON_SELF", "AURA_CAST_ON_OTHER",
    ]);
    spell::install(lua)?;
    files::install(lua)?;
    scripts::install(lua)?;
    data::install(lua)?;
    unitdata::install(lua)?;

    // GetUnitField(unit, field[, copy]): "aura" is the unit's 48 aura slots, 1-based (debuffs
    // 33-48), as spell ids; "auraApplications" the same slots' stacks minus one, the wire's
    // encoding; "health"/"maxHealth" the unit's. Slots are stable where UnitBuff's indexes shift.
    lua.globals().set(
        "GetUnitField",
        lua.create_function(|lua, (token, field, _copy): (Value, Value, Option<Value>)| {
            const USAGE: &str = "Usage: GetUnitField(unitToken, fieldName, [copy])";
            let token = crate::script::binding_abi::string_arg(lua, token, USAGE)?;
            let field = crate::script::binding_abi::string_arg(lua, field, USAGE)?;
            match field.as_str() {
                "health" | "maxHealth" => {
                    let f: mlua::Function = lua
                        .globals()
                        .get(if field == "health" { "UnitHealth" } else { "UnitHealthMax" })?;
                    return f.call::<Value>(token);
                }
                "aura" | "auraApplications" => {}
                other => {
                    return match unitdata::field(lua, &token, other)? {
                        Some(v) => Ok(v),
                        None => Err(mlua::Error::runtime(format!("GetUnitField: unknown field {other}"))),
                    };
                }
            }
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &token)?
            };
            let Some(guid) = guid else { return Ok(Value::Nil) };
            let mut slots: Vec<(u8, u32, u8)> = Vec::new();
            crate::script::aura::read_auras_of(lua, Some(guid), |list| {
                if let Some(list) = list {
                    list.find(&mut |a| {
                        let s = a.state();
                        slots.push((s.slot, s.spell_id, s.count));
                        false
                    });
                }
            });
            let t = lua.create_table()?;
            let apps = field == "auraApplications";
            for i in 1..=48u8 {
                let v = slots
                    .iter()
                    .find(|(slot, _, _)| *slot + 1 == i)
                    .map_or(0, |&(_, id, count)| if apps { u32::from(count.saturating_sub(1)) } else { id });
                t.raw_set(i64::from(i), i64::from(v))?;
            }
            Ok(Value::Table(t))
        })?,
    )?;

    // __nampower_register_cvar(name, default): RegisterCVar outside the 30-CVar Lua limit.
    lua.globals().set(
        "__nampower_register_cvar",
        lua.create_function(|lua, (name, value): (String, String)| {
            let before = lua.app_data_ref::<crate::script::Model>().expect("model").cvar_lua_created;
            let r = lua
                .globals()
                .get::<mlua::Function>("RegisterCVar")?
                .call::<()>((name, value));
            lua.app_data_mut::<crate::script::Model>().expect("model").cvar_lua_created = before;
            r
        })?,
    )?;

    for (name, src) in CHUNKS {
        lua.load(*src).set_name(format!("@nampower\\{name}")).exec()?;
    }
    Ok(())
}
