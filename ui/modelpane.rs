//! What `lua/modelpane.lua` needs of the character panes (`model/Subject.cpp`, `Camera.cpp`,
//! `Animation.cpp`, `KeepOnHide.cpp`, `ItemDisplay.cpp`, `DressUp.cpp`) and of a tooltip's
//! texture and game object (`tooltip/AddTexture.cpp`, `gameobject/Tooltip.cpp`).

use mlua::{Lua, Table};

use super::auras::guid_string;
use crate::script::live::{ask, LiveQuery};
use crate::script::object::frame_handle_of;
use crate::script::region::region_handle_of;
use crate::script::Model;
use crate::widget::{InstalledCamera, KindState, ModelState, OctoRest, FIXED_CAMERA};

/// A unit's display ID, `None` for one the client does not hold.
pub struct UnitDisplayNow(pub u64);

impl LiveQuery for UnitDisplayNow {
    type Answer = Option<u32>;
}

/// The name, `""` while unknown, and the entry of a game object the client holds.
pub struct ObjectNow(pub u64);

impl LiveQuery for ObjectNow {
    type Answer = Option<(String, u32)>;
}

/// The model file of an item whose record is cached, and its skin.
pub struct ItemModelNow(pub u32);

impl LiveQuery for ItemModelNow {
    type Answer = Option<(String, Option<String>)>;
}

fn with_pane<R>(lua: &Lua, pane: &Table, f: impl FnOnce(&mut ModelState) -> R) -> mlua::Result<R> {
    let h = frame_handle_of(lua, pane)?;
    let mut model = lua.app_data_mut::<Model>().expect("model app_data");
    match model.arena.frame_mut(h).map(|f| &mut f.kind_state) {
        Some(KindState::Model(m)) => Ok(f(m)),
        _ => Err(mlua::Error::runtime("Wrong object type for member function")),
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_pane(pane) -> display shown, unit GUID, a model stands there
    g.set(
        "__classicapi_pane",
        lua.create_function(|lua, pane: Table| {
            with_pane(lua, &pane, |m| {
                let c = m.character.as_ref();
                let guid = c.map_or(0, |c| c.guid);
                let stands = m.path.is_some() || c.is_some_and(|c| c.copy.is_some());
                (c.map_or(0, |c| c.display), (guid != 0).then(|| guid_string(guid)), stands)
            })
        })?,
    )?;
    // __classicapi_unit_display(pane) -> the display ID of the pane's unit, or nil
    g.set(
        "__classicapi_unit_display",
        lua.create_function(|lua, pane: Table| {
            let guid = with_pane(lua, &pane, |m| m.character.as_ref().map_or(0, |c| c.guid))?;
            Ok(ask(lua, &UnitDisplayNow(guid)).flatten())
        })?,
    )?;
    // __classicapi_creature_display(creatureID) -> its first display, nil when not cached
    g.set(
        "__classicapi_creature_display",
        lua.create_function(|lua, id: u32| Ok(ask(lua, &super::loads::CreatureDisplayNow(id)).flatten()))?,
    )?;
    // __classicapi_pane_rest(pane, animation, variation[, frame])
    g.set(
        "__classicapi_pane_rest",
        lua.create_function(|lua, (pane, id, variation, frozen): (Table, f64, i32, Option<f64>)| {
            with_pane(lua, &pane, |m| {
                if let Some(c) = &mut m.character {
                    c.octo.rest_pending = true;
                    c.octo.rest = Some(OctoRest {
                        anim_id: id as u16,
                        variation,
                        frozen: frozen.map(|ms| ms.max(0.0) as u32),
                    });
                }
            })
        })?,
    )?;
    // __classicapi_pane_set(pane, "blend"|"keep", value)
    g.set(
        "__classicapi_pane_set",
        lua.create_function(|lua, (pane, what, on): (Table, String, bool)| {
            let h = frame_handle_of(lua, &pane)?;
            let visible = lua
                .app_data_ref::<Model>()
                .and_then(|m| m.arena.frame(h).map(|f| f.effective_visible))
                .unwrap_or(false);
            with_pane(lua, &pane, |m| {
                let Some(c) = &mut m.character else { return };
                if what == "blend" {
                    c.octo.do_blend = on;
                    return;
                }
                let kept = std::mem::replace(&mut c.octo.keep, on);
                if kept && !on && !visible {
                    m.clear_file();
                }
            })
        })?,
    )?;
    // __classicapi_pane_round(pane, on)
    g.set(
        "__classicapi_pane_round",
        lua.create_function(|lua, (pane, on): (Table, bool)| with_pane(lua, &pane, |m| m.octo_round = on))?,
    )?;
    // __classicapi_pane_kit(pane, kit, one-shot)
    g.set(
        "__classicapi_pane_kit",
        lua.create_function(|lua, (pane, kit, once): (Table, u32, bool)| {
            with_pane(lua, &pane, |m| {
                if let Some(c) = &mut m.character {
                    c.octo.kit_serial += 1;
                    let serial = c.octo.kit_serial;
                    c.octo.kits.push((kit, once, serial));
                }
            })
        })?,
    )?;
    // __classicapi_pane_camera(pane, zoom, distance scale)
    g.set(
        "__classicapi_pane_camera",
        lua.create_function(|lua, (pane, zoom, scale): (Table, f32, f32)| {
            with_pane(lua, &pane, |m| {
                if let Some(c) = &mut m.character {
                    (c.octo.zoom, c.octo.farther) = (zoom, scale - 1.0);
                }
            })
        })?,
    )?;
    // __classicapi_pane_has_anim(pane, animation): the model's file lists it
    g.set(
        "__classicapi_pane_has_anim",
        lua.create_function(|lua, (pane, id): (Table, f64)| {
            let path = with_pane(lua, &pane, |m| m.path.clone())?;
            if let Some(path) = path {
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                return Ok(model.model_facts_for(&path).is_some_and(|f| f.owns(id as u16)));
            }
            with_pane(lua, &pane, |m| {
                let anims = m.character.as_ref().filter(|c| c.copy.is_some());
                anims.and_then(|c| c.octo.anims.as_ref()).is_some_and(|a| a.contains(&(id as u16)))
            })
        })?,
    )?;
    // __classicapi_pane_item(pane, itemID) -> shown: the item's model on the pane
    g.set(
        "__classicapi_pane_item",
        lua.create_function(|lua, (pane, item): (Table, u32)| {
            let Some((path, skin)) = ask(lua, &ItemModelNow(item)).flatten() else {
                with_pane(lua, &pane, |m| m.clear_file())?;
                return Ok(false);
            };
            let set: mlua::Function = pane.get("SetModel")?;
            set.call::<()>((&pane, path.clone()))?;
            with_pane(lua, &pane, |m| {
                m.icon = skin.map(|s| format!("skin:{s}"));
                // No item model has a camera of its own.
                m.camera_pending = None;
                m.camera = Some(InstalledCamera { file: path, index: FIXED_CAMERA });
            })?;
            Ok(true)
        })?,
    )?;
    // __classicapi_pane_weapons(sheathed, hidden)
    g.set(
        "__classicapi_pane_weapons",
        lua.create_function(|lua, (sheathed, hide): (bool, bool)| {
            crate::script::dressup::set_weapons(lua, sheathed, hide)
        })?,
    )?;
    // __classicapi_tip_texture(tooltip, texture, width) -> placed
    g.set(
        "__classicapi_tip_texture",
        lua.create_function(|lua, (tip, texture, width): (Table, Table, f32)| {
            let (h, rh) = (frame_handle_of(lua, &tip)?, region_handle_of(lua, &texture)?);
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            Ok(crate::script::tooltip::size::add_texture(&mut model, h, rh, width))
        })?,
    )?;
    // __classicapi_tip_object(tooltip) -> has one[, name, entry, GUID]: the last three when the
    // client holds the object
    g.set(
        "__classicapi_tip_object",
        lua.create_function(|lua, tip: Table| {
            let h = frame_handle_of(lua, &tip)?;
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                match model.arena.frame(h).map(|f| &f.kind_state) {
                    Some(KindState::Tooltip(t)) => t.object_guid,
                    _ => None,
                }
            };
            let Some(guid) = guid.filter(|&g| g != 0) else {
                return Ok((false, None, None, None));
            };
            Ok(match ask(lua, &ObjectNow(guid)).flatten() {
                Some((name, entry)) => (true, Some(name), Some(entry), Some(guid_string(guid))),
                None => (true, None, None, None),
            })
        })?,
    )?;
    Ok(())
}
