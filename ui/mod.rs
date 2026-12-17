//! nampower (<https://github.com/Emyrk/nampower>) for benilla-octo, built from what the installed
//! addons call. grom's benilla-octo `script/compat/nampower.rs` is the reference.
//!
//! `GetNampowerVersion` is deliberately not defined yet: addons gate whole features on it (pfUI's
//! debuff tracking at 3.0, DoiteAuras at 4.1.3, SuperCleveRoidMacros per function), and claiming
//! a version turns those on before the events and spell queue they need exist here.

pub mod cooldown;
pub mod crypt;
pub mod data;
pub mod files;
pub mod inventory;
pub mod scripts;
pub mod spell;
pub mod unitdata;

use mlua::{Lua, MultiValue, Value};

use crate::script::Model;

const CHUNKS: &[(&str, &str)] = &[
    ("book.lua", include_str!("lua/book.lua")),
    ("scripts.lua", include_str!("lua/scripts.lua")),
];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    crate::script::glue::octo_add_events(&[
        "SPELL_QUEUE_EVENT", "SPELL_START_SELF", "SPELL_START_OTHER", "SPELL_GO_SELF", "SPELL_GO_OTHER",
        "SPELL_FAILED_OTHER", "SPELL_DELAYED_SELF", "SPELL_DELAYED_OTHER",
        "BUFF_ADDED_SELF", "BUFF_ADDED_OTHER", "BUFF_REMOVED_SELF", "BUFF_REMOVED_OTHER",
        "DEBUFF_ADDED_SELF", "DEBUFF_ADDED_OTHER", "DEBUFF_REMOVED_SELF", "DEBUFF_REMOVED_OTHER",
        "AURA_CAST_ON_SELF", "AURA_CAST_ON_OTHER",
        "UNIT_PET_GUID", "UNIT_HEALTH_GUID", "UNIT_MANA_GUID", "UNIT_RAGE_GUID", "UNIT_ENERGY_GUID",
        "UNIT_FLAGS_GUID", "UNIT_AURA_GUID", "UNIT_DYNAMIC_FLAGS_GUID", "UNIT_NAME_UPDATE_GUID",
        "UNIT_PORTRAIT_UPDATE_GUID", "UNIT_MODEL_CHANGED_GUID", "UNIT_INVENTORY_CHANGED_GUID",
        "PLAYER_GUILD_UPDATE_GUID",
        "SPELL_HEAL_BY_SELF", "SPELL_HEAL_BY_OTHER", "SPELL_HEAL_ON_SELF",
        "SPELL_ENERGIZE_BY_SELF", "SPELL_ENERGIZE_BY_OTHER", "SPELL_ENERGIZE_ON_SELF",
        "SPELL_DAMAGE_EVENT_SELF", "SPELL_DAMAGE_EVENT_OTHER", "SPELL_MISS_SELF", "SPELL_MISS_OTHER",
        "SPELL_DISPEL_BY_SELF", "SPELL_DISPEL_BY_OTHER", "ENVIRONMENTAL_DMG_SELF", "ENVIRONMENTAL_DMG_OTHER",
        "DAMAGE_SHIELD_SELF", "DAMAGE_SHIELD_OTHER", "AUTO_ATTACK_SELF", "AUTO_ATTACK_OTHER", "UNIT_DIED", "UNIT_COMBAT_GUID", "BUFF_UPDATE_DURATION_SELF", "DEBUFF_UPDATE_DURATION_SELF",
        "KEY_DOWN", "KEY_UP", "SPELL_CAST_EVENT", "SPELL_FAILED_SELF", "SPELL_CHANNEL_START", "SPELL_CHANNEL_UPDATE",
    ]);
    spell::install(lua)?;
    files::install(lua)?;
    files::install_keys();
    cooldown::install(lua)?;
    inventory::install(lua)?;
    scripts::install(lua)?;
    data::install(lua)?;
    unitdata::install(lua)?;

    // StartItemExport(): sets the export going (`items.cpp`); the DLL's per-frame step,
    // `ProcessItemExport`, is commented out in `main.cpp`, so nothing more ever happens.
    lua.globals().set("StartItemExport", lua.create_function(|_, _: MultiValue| Ok(()))?)?;

    // GetUnitField(unit, field[, copy]): one descriptor field (UNIT_FIELDS.md); nil for a unit with
    // no object; "Unknown field name" for a name nampower does not have.
    lua.globals().set(
        "GetUnitField",
        lua.create_function(|lua, args: mlua::MultiValue| {
            const USAGE: &str = "Usage: GetUnitField(unitToken, fieldName, [copy]) - unitToken can be 'player', 'target', 'pet', etc., or a GUID string";
            let a: Vec<Value> = args.into_iter().collect();
            let text = |v: Option<&Value>| match v {
                Some(Value::String(s)) => Some(s.to_string_lossy().to_string()),
                Some(Value::Integer(i)) => Some(i.to_string()),
                Some(Value::Number(n)) => Some(n.to_string()),
                _ => None,
            };
            let (Some(token), Some(field)) = (text(a.first()), text(a.get(1))) else {
                return Err(mlua::Error::runtime(USAGE));
            };
            match unitdata::field(lua, &token, &field)? {
                Some(Value::Nil) if field == "aura" || field == "auraApplications" => {
                    aura_slots_fallback(lua, &token, field == "auraApplications")
                }
                Some(v) => Ok(v),
                None => Err(mlua::Error::runtime("Unknown field name")),
            }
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

/// The login screens' VM: the file functions and the password pair (`files::install_glue`).
pub(crate) fn install_glue(lua: &Lua) -> mlua::Result<()> {
    files::install_glue(lua)
}

/// A unit whose descriptor was never published (the addon test VM, which seats auras but no
/// objects): its aura slots off the aura list, as the descriptor would read them.
fn aura_slots_fallback(lua: &Lua, token: &str, apps: bool) -> mlua::Result<Value> {
    let guid = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        crate::script::unit::guid_of(lua, &model, token).ok().flatten()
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
    for i in 1..=48u8 {
        let v = slots
            .iter()
            .find(|(slot, _, _)| *slot + 1 == i)
            .map_or(0, |&(_, id, count)| if apps { u32::from(count.saturating_sub(1)) } else { id });
        t.raw_set(i64::from(i), i64::from(v))?;
    }
    Ok(Value::Table(t))
}
