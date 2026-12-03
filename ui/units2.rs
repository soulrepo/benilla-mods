//! ClassicAPI's `UnitSubName` and `C_NamePlate`'s plate lookups (`GetNamePlates`,
//! `GetNamePlateGUIDs`, `GetNamePlateForUnit`, `GetNamePlateForGUID`), over the core's unit
//! snapshot and nameplate pool.

use mlua::{Lua, Table, Value};

use crate::script::Model;

fn plate_frame(lua: &Lua, frame: crate::widget::FrameHandle) -> mlua::Result<Table> {
    let id = lua.app_data_mut::<Model>().expect("model app_data").frame_id(frame);
    crate::script::object::frame_wrapper(lua, id)
}

fn guid_of(lua: &Lua, token: &str) -> Option<u64> {
    if let Some(hex) = token.strip_prefix("0x").or_else(|| token.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).ok();
    }
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    crate::script::unit::guid_of(lua, &model, token).ok().flatten()
}

fn plate_for(lua: &Lua, guid: Option<u64>) -> mlua::Result<Option<Table>> {
    let Some(guid) = guid.filter(|g| *g != 0) else { return Ok(None) };
    let frame = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        model.nameplates.octo_live().into_iter().find(|(_, g)| *g == guid).map(|(f, _)| f)
    };
    frame.map(|f| plate_frame(lua, f)).transpose()
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    // __classicapi_unit_event(frame, event, units...): RegisterUnitEvent's filter (no units
    // clears it); __classicapi_unit_event_clear(frame[, event]): Unregister*'s.
    lua.globals().set(
        "__classicapi_unit_event",
        lua.create_function(|lua, args: mlua::MultiValue| {
            let mut it = args.into_iter();
            let Some(mlua::Value::Table(frame)) = it.next() else { return Ok(()) };
            let Some(mlua::Value::String(event)) = it.next() else { return Ok(()) };
            let units: Vec<String> = it
                .filter_map(|v| match v {
                    mlua::Value::String(s) => Some(s.to_string_lossy().to_string()),
                    _ => None,
                })
                .collect();
            let h = crate::script::object::frame_handle_of(lua, &frame)?;
            let id = lua.app_data_mut::<crate::script::Model>().expect("model").frame_id(h);
            if let Ok(mut m) = crate::script::tick::OCTO_UNIT_EVENTS.write() {
                let m = m.get_or_insert_with(Default::default);
                let rows = m.entry(id).or_default();
                if units.is_empty() {
                    rows.remove(&event.to_string_lossy().to_string());
                } else {
                    rows.insert(event.to_string_lossy().to_string(), units);
                }
            }
            Ok(())
        })?,
    )?;
    lua.globals().set(
        "__classicapi_unit_event_clear",
        lua.create_function(|lua, (frame, event): (mlua::Table, Option<String>)| {
            let h = crate::script::object::frame_handle_of(lua, &frame)?;
            let id = lua.app_data_mut::<crate::script::Model>().expect("model").frame_id(h);
            if let Ok(mut m) = crate::script::tick::OCTO_UNIT_EVENTS.write() {
                if let Some(m) = m.as_mut() {
                    match event {
                        Some(e) => {
                            if let Some(rows) = m.get_mut(&id) {
                                rows.remove(&e);
                            }
                        }
                        None => {
                            m.remove(&id);
                        }
                    }
                }
            }
            Ok(())
        })?,
    )?;
    let g = lua.globals();
    g.set(
        "UnitSubName",
        lua.create_function(|lua, token: String| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(crate::script::unit::view(lua, &model, &token).and_then(|u| u.subtitle.clone()))
        })?,
    )?;
    let ns: Table = match g.get::<Value>("C_NamePlate")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    ns.set(
        "GetNamePlates",
        lua.create_function(|lua, _: Option<Value>| {
            let live = lua.app_data_ref::<Model>().expect("model app_data").nameplates.octo_live();
            let out = lua.create_table()?;
            for (i, (frame, _)) in (1..).zip(live) {
                out.raw_set(i, plate_frame(lua, frame)?)?;
            }
            Ok(out)
        })?,
    )?;
    ns.set(
        "GetNamePlateGUIDs",
        lua.create_function(|lua, ()| {
            let live = lua.app_data_ref::<Model>().expect("model app_data").nameplates.octo_live();
            let out = lua.create_table()?;
            for (i, (_, guid)) in (1..).zip(live) {
                out.raw_set(i, format!("0x{guid:016X}"))?;
            }
            Ok(out)
        })?,
    )?;
    ns.set(
        "GetNamePlateForUnit",
        lua.create_function(|lua, token: Option<String>| {
            let guid = token.as_deref().and_then(|t| guid_of(lua, t));
            plate_for(lua, guid)
        })?,
    )?;
    ns.set(
        "GetNamePlateForGUID",
        lua.create_function(|lua, guid: Option<String>| {
            let guid = guid.as_deref().and_then(|t| guid_of(lua, t));
            plate_for(lua, guid)
        })?,
    )?;
    g.set("C_NamePlate", ns)?;

    // SetOverrideBinding(owner, isPriority, "KEY"[, "COMMAND"]) and ClearOverrideBindings(owner):
    // unsaved bindings a frame owns, over the saved ones while they stand (the core's
    // `KeybindState::octo_set_override`). No UPDATE_BINDINGS: pfUI rebuilds its overrides on it.
    g.set(
        "SetOverrideBinding",
        lua.create_function(
            |lua, (owner, priority, key, command): (Table, Value, String, Option<String>)| {
                let owner = crate::script::object::decode_id(&owner)
                    .map_err(|_| mlua::Error::runtime("Usage: SetOverrideBinding(owner, isPriority, \"KEY\" [, \"COMMAND\"])"))?;
                let priority = !matches!(priority, Value::Nil | Value::Boolean(false));
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                model.keybinds.octo_set_override(owner, priority, &key, command.as_deref());
                Ok(())
            },
        )?,
    )?;
    g.set(
        "ClearOverrideBindings",
        lua.create_function(|lua, owner: Table| {
            let owner = crate::script::object::decode_id(&owner)
                .map_err(|_| mlua::Error::runtime("Usage: ClearOverrideBindings(owner)"))?;
            lua.app_data_mut::<Model>().expect("model app_data").keybinds.octo_clear_overrides(owner);
            Ok(())
        })?,
    )?;
    Ok(())
}
