//! More of the later clients' widget methods, by what they need from the core: keyboard input that
//! goes on past the frame that took it, links switched off, which events a frame hears, and a
//! slider's drag. `lua/widgets3.lua` checks the arguments and gives them to the method tables.

use mlua::{Lua, MultiValue, Table, Value};

use crate::script::object::frame_handle_of;
use crate::script::Model;
use crate::widget::{FrameHandle, KindState};

fn set_in(set: &mut std::collections::HashSet<FrameHandle>, h: FrameHandle, on: bool) {
    if on {
        set.insert(h);
    } else {
        set.remove(&h);
    }
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.app_data_mut::<Model>().expect("model app_data").arena.octo_alpha_on();
    let g = lua.globals();
    // __classicapi_ignore_alpha(object [, ignore]) -> ignore (frame/IgnoreParentAlpha.cpp).
    g.set(
        "__classicapi_ignore_alpha",
        lua.create_function(|lua, (object, ignore): (Table, Option<bool>)| {
            if let Ok(rh) = crate::script::region::region_handle_of(lua, &object) {
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                if let Some(on) = ignore {
                    let changed = if on {
                        model.octo_own_alpha_regions.insert(rh)
                    } else {
                        model.octo_own_alpha_regions.remove(&rh)
                    };
                    if changed {
                        model.paint_dirty_regions.push(rh);
                    }
                }
                return Ok(model.octo_own_alpha_regions.contains(&rh));
            }
            let h = frame_handle_of(lua, &object)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            if let Some(on) = ignore {
                model.arena.octo_ignore_parent_alpha(h, on);
            }
            Ok(model.arena.octo_ignores_parent_alpha(h))
        })?,
    )?;
    // __classicapi_drawn_alpha(frame) -> 0..1 (frame/Modern.cpp GetEffectiveAlpha).
    g.set(
        "__classicapi_drawn_alpha",
        lua.create_function(|lua, frame: Table| {
            let h = frame_handle_of(lua, &frame)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(model.arena.frame(h).map_or(1.0, |f| crate::color::alpha_f64(f.alpha)))
        })?,
    )?;
    // __classicapi_propagate_keys(frame [, on]) -> on (frame/KeyboardPropagation.cpp).
    g.set(
        "__classicapi_propagate_keys",
        lua.create_function(|lua, (frame, on): (Table, Option<bool>)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            if let Some(on) = on {
                set_in(&mut model.octo_propagate_keys, h, on);
            }
            Ok(model.octo_propagate_keys.contains(&h))
        })?,
    )?;
    // __classicapi_links_off(frame [, off]) -> off (frame/HyperlinksEnabled.cpp).
    g.set(
        "__classicapi_links_off",
        lua.create_function(|lua, (frame, off): (Table, Option<bool>)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            if let Some(off) = off {
                set_in(&mut model.octo_links_off, h, off);
            }
            Ok(model.octo_links_off.contains(&h))
        })?,
    )?;
    // __classicapi_event_registered(frame, event) -> registered, unit... | nil
    // (frame/UnitEvent.cpp IsEventRegistered).
    g.set(
        "__classicapi_event_registered",
        lua.create_function(|lua, (frame, event): (Table, String)| {
            let h = frame_handle_of(lua, &frame)?;
            let (id, on) = {
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                let on = (model.frame_events.get(&h))
                    .is_some_and(|set| set.iter().any(|e| e.eq_ignore_ascii_case(&event)));
                (model.frame_id(h), on)
            };
            let mut units = Vec::new();
            if on {
                if let Ok(events) = crate::script::tick::OCTO_UNIT_EVENTS.read() {
                    units = (events.iter())
                        .filter(|(e, _)| e.eq_ignore_ascii_case(&event))
                        .find_map(|(_, rows)| rows.get(&id).cloned())
                        .unwrap_or_default();
                }
            }
            let mut out = vec![Value::Boolean(on)];
            if units.is_empty() {
                out.push(Value::Nil);
            }
            for u in units {
                out.push(Value::String(lua.create_string(&u)?));
            }
            Ok(MultiValue::from_iter(out))
        })?,
    )?;
    // __classicapi_dragging_thumb(slider) (slider/Value.cpp IsDraggingThumb).
    g.set(
        "__classicapi_dragging_thumb",
        lua.create_function(|lua, slider: Table| {
            let h = frame_handle_of(lua, &slider)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(model.slider_drag.is_some_and(|d| d.slider == h))
        })?,
    )?;
    // __classicapi_read_only(editbox [, on]) -> on (editbox/ReadOnly.cpp).
    g.set(
        "__classicapi_read_only",
        lua.create_function(|lua, (frame, on): (Table, Option<bool>)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            if let Some(on) = on {
                set_in(&mut model.octo_read_only, h, on);
            }
            Ok(model.octo_read_only.contains(&h))
        })?,
    )?;
    // __classicapi_highlight_color(editbox [, r, g, b, a]) -> r, g, b, a: bytes
    // (editbox/Methods.cpp).
    g.set(
        "__classicapi_highlight_color",
        lua.create_function(|lua, (frame, c): (Table, mlua::Variadic<u8>)| {
            if let [r, g, b, a] = c[..] {
                let color = crate::color::Rgba8::rgba(r, g, b, a);
                crate::script::editbox::set_selection_color(lua, &frame, color)?;
            }
            let h = frame_handle_of(lua, &frame)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            match model.arena.frame(h).map(|f| &f.kind_state) {
                Some(KindState::EditBox(eb)) => {
                    let [r, g, b, a] = eb.highlight_color.to_f32();
                    Ok((r, g, b, a))
                }
                _ => Err(mlua::Error::runtime("Wrong object type for member function")),
            }
        })?,
    )?;
    // __classicapi_insert_top(frame [, on]) -> on (scrollingmessageframe/InsertMode.cpp).
    g.set(
        "__classicapi_insert_top",
        lua.create_function(|lua, (frame, on): (Table, Option<bool>)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            if let Some(on) = on {
                set_in(&mut model.octo_insert_top, h, on);
                model.paint_full_dirty = true;
            }
            Ok(model.octo_insert_top.contains(&h))
        })?,
    )?;
    // __classicapi_slider(slider, drags between steps, steps per page) (slider/Value.cpp).
    g.set(
        "__classicapi_slider",
        lua.create_function(|lua, (frame, free, pages): (Table, bool, i8)| {
            let h = frame_handle_of(lua, &frame)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            if free || pages != 0 {
                model.octo_sliders.insert(h, (free, pages));
            } else {
                model.octo_sliders.remove(&h);
            }
            Ok(())
        })?,
    )?;
    // __classicapi_bar_shown(bar [, share]): the share drawn, or its value's again.
    g.set(
        "__classicapi_bar_shown",
        lua.create_function(|lua, (bar, shown): (Table, Option<f32>)| {
            let h = frame_handle_of(lua, &bar)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            crate::script::statusbar::octo_set_mode(&mut model, h, |m| m.shown = shown);
            Ok(())
        })?,
    )?;
    // __classicapi_tooltip_sizes(tooltip) -> minimum width, padding (tooltip/Layout.cpp).
    g.set(
        "__classicapi_tooltip_sizes",
        lua.create_function(|lua, tip: Table| {
            let h = frame_handle_of(lua, &tip)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            match model.arena.frame(h).map(|f| &f.kind_state) {
                Some(KindState::Tooltip(t)) => Ok((t.min_width, t.padding)),
                _ => Err(mlua::Error::runtime("Wrong object type for member function")),
            }
        })?,
    )?;
    Ok(())
}
