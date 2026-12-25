//! More of the later clients' widget methods, by what they need from the core: keyboard input that
//! goes on past the frame that took it, links switched off, which events a frame hears, and a
//! slider's drag. `lua/widgets3.lua` checks the arguments and gives them to the method tables.

use mlua::{Lua, MultiValue, Table, Value};

use crate::script::object::frame_handle_of;
use crate::script::region::region_handle_of;
use crate::script::Model;
use crate::script::octo_region_input::{self, Target};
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
    regions(lua)
}

/// The frame or region a wrapper names.
fn target_of(lua: &Lua, t: &Table) -> mlua::Result<Target> {
    match region_handle_of(lua, t) {
        Ok(rh) => Ok(Target::Region(rh)),
        Err(_) => frame_handle_of(lua, t).map(Target::Frame),
    }
}

/// Mouse input on textures and font strings, clicks passed on, scripted input, and where an
/// object was created.
fn regions(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_region_input(region, motion, click, wheel, passes motion, passes clicks,
    // buttons let through) (frame/RegionInput.cpp).
    g.set(
        "__classicapi_region_input",
        lua.create_function(
            |lua, (t, motion, click, wheel, pm, pc, pass): (Table, bool, bool, bool, bool, bool, Vec<String>)| {
                let rh = region_handle_of(lua, &t)?;
                let input = octo_region_input::RegionInput {
                    motion,
                    click,
                    wheel,
                    propagates_motion: pm,
                    propagates_clicks: pc,
                    pass,
                };
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                if input == Default::default() {
                    model.octo_region_input.remove(&rh);
                    // The next pass of the mouse still has to take the motion off it.
                    model.hover_cache = None;
                } else {
                    model.octo_region_input.insert(rh, input);
                }
                Ok(())
            },
        )?,
    )?;
    // __classicapi_region_watch(region, has OnShow or OnHide, has OnMouseWheel).
    g.set(
        "__classicapi_region_watch",
        lua.create_function(|lua, (t, shows, wheel): (Table, bool, bool)| {
            let rh = region_handle_of(lua, &t)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            for (set, on) in [(true, shows), (false, wheel)] {
                let set = if set { &mut model.octo_region_watch } else { &mut model.octo_region_wheel };
                if on {
                    set.insert(rh);
                } else {
                    set.remove(&rh);
                }
            }
            Ok(())
        })?,
    )?;
    // __classicapi_propagate_clicks(frame, on) (frame/MouseInput.cpp).
    g.set(
        "__classicapi_propagate_clicks",
        lua.create_function(|lua, (t, on): (Table, bool)| {
            let h = frame_handle_of(lua, &t)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            set_in(&mut model.octo_propagate_clicks, h, on);
            Ok(())
        })?,
    )?;
    // __classicapi_mouse_foci() -> { frames and regions the motion is on, top first }.
    g.set(
        "__classicapi_mouse_foci",
        lua.create_function(|lua, ()| {
            let ids: Vec<(bool, u32)> = {
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                let foci = octo_region_input::foci(&model);
                foci.into_iter()
                    .map(|t| match t {
                        Target::Region(rh) => (true, model.region_id(rh)),
                        Target::Frame(h) => (false, model.frame_id(h)),
                    })
                    .collect()
            };
            let out = lua.create_table()?;
            for (region, id) in ids {
                out.push(if region {
                    crate::script::region::region_wrapper(lua, id)?
                } else {
                    crate::script::object::frame_wrapper(lua, id)?
                })?;
            }
            Ok(out)
        })?,
    )?;
    // __classicapi_scripted_focus(object, enter, motion), __classicapi_scripted_button(object,
    // down, button) (frame/ScriptedInput.cpp): the click lands in the middle of the object.
    g.set(
        "__classicapi_scripted_focus",
        lua.create_function(|lua, (t, enter, motion): (Table, bool, bool)| {
            octo_region_input::focus(lua, target_of(lua, &t)?, enter, motion);
            Ok(())
        })?,
    )?;
    g.set(
        "__classicapi_scripted_button",
        lua.create_function(|lua, (t, down, button): (Table, bool, String)| {
            let target = target_of(lua, &t)?;
            let at = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                octo_region_input::middle(&model, target)
            };
            if down {
                octo_region_input::press(lua, target, &button, at);
            } else {
                octo_region_input::release(lua, target, &button, at, true);
            }
            Ok(())
        })?,
    )?;
    // __classicapi_dragging(frame): the mouse moves or resizes it now.
    g.set(
        "__classicapi_dragging",
        lua.create_function(|lua, t: Table| {
            let h = frame_handle_of(lua, &t)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(model.moving.as_ref().is_some_and(|m| m.octo_frame() == h))
        })?,
    )?;
    // __classicapi_source(object) -> "file:line" | nil; a region with none answers its frame's.
    g.set(
        "__classicapi_source",
        lua.create_function(|lua, t: Table| {
            let target = target_of(lua, &t)?;
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            let h = match target {
                Target::Region(rh) => {
                    let id = model.region_id(rh);
                    if let Some(at) = model.octo_sources.get(id) {
                        return Ok(Some(at));
                    }
                    let Some(owner) = model.arena.region(rh).map(|r| r.owner) else { return Ok(None) };
                    owner
                }
                Target::Frame(h) => h,
            };
            let id = model.frame_id(h);
            Ok(model.octo_sources.get(id))
        })?,
    )?;
    g.set(
        "__classicapi_source_exclude",
        lua.create_function(|lua, name: String| {
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            let list = &mut model.octo_sources.excludes;
            if !list.iter().any(|e| e.eq_ignore_ascii_case(&name)) {
                list.push(name);
            }
            Ok(())
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::script::{PointerTarget, UiScript, WheelWalk};

    fn vm(body: &str) -> UiScript {
        let mut s = UiScript::new().unwrap();
        s.set_screen_size(800.0, 600.0);
        s.run("UIParent = CreateFrame('Frame', 'UIParent') UIParent:SetAllPoints() got = {}").unwrap();
        s.run(body).unwrap();
        s.resolve();
        s
    }

    fn got(s: &mut UiScript) -> String {
        s.eval::<String>("local t = table.concat(got, ' ') got = {} return t").unwrap()
    }

    #[test]
    fn a_texture_takes_the_mouse_over_its_frame() {
        let mut s = vm(
            r#"
            f = CreateFrame("Button", "Under", UIParent)
            f:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 0, 0) f:SetWidth(200) f:SetHeight(200)
            f:EnableMouseWheel(true)
            t = f:CreateTexture("Over", "ARTWORK")
            t:SetPoint("BOTTOMLEFT", f, "BOTTOMLEFT", 0, 0) t:SetWidth(100) t:SetHeight(100)
            t:SetTexture(1, 0, 0)
            for _, o in ipairs({ f, t }) do
                for _, n in ipairs({ "OnEnter", "OnLeave", "OnMouseDown", "OnMouseUp", "OnMouseWheel", "OnShow", "OnHide" }) do
                    local n = n
                    o:SetScript(n, function(self, a, b)
                        table.insert(got, self:GetName() .. n .. (type(a) == "string" and a or "") .. (b == true and "In" or ""))
                    end)
                end
            end
            f:SetScript("OnClick", function() table.insert(got, "Click") end)
            t:EnableMouse(true) t:EnableMouseWheel(true)
        "#,
        );
        s.mouse_move(50.0, 50.0);
        assert_eq!(got(&mut s), "OverOnEnter");
        assert!(s.eval::<bool>("return t:IsMouseMotionFocus() and GetMouseFoci()[1] == t and not GetMouseFoci()[2]").unwrap());
        let press = |s: &mut UiScript| {
            let to = s.mouse_button_to(50.0, 50.0, "LeftButton", true);
            s.mouse_button_to(50.0, 50.0, "LeftButton", false);
            to
        };
        assert_eq!(press(&mut s), PointerTarget::Ui);
        assert_eq!(got(&mut s), "OverOnMouseDownLeftButton OverOnMouseUpLeftButtonIn");
        assert_eq!(s.mouse_wheel(50.0, 50.0, 1.0), WheelWalk::Frame);
        assert_eq!(got(&mut s), "OverOnMouseWheel");

        // Both halves passed on: the button has them too, and is clicked.
        s.run("t:SetPropagateMouseMotion(true) t:SetPropagateMouseClicks(true)").unwrap();
        s.mouse_move(51.0, 50.0);
        assert_eq!(got(&mut s), "UnderOnEnter");
        press(&mut s);
        assert_eq!(
            got(&mut s),
            "OverOnMouseDownLeftButton UnderOnMouseDownLeftButton OverOnMouseUpLeftButtonIn UnderOnMouseUpLeftButton Click"
        );
        // The button let through: the press is the frame's alone.
        s.run("t:SetPropagateMouseClicks(false) t:SetPassThroughButtons('LeftButton')").unwrap();
        press(&mut s);
        assert_eq!(got(&mut s), "UnderOnMouseDownLeftButton UnderOnMouseUpLeftButton Click");
        // Off the texture.
        s.mouse_move(150.0, 50.0);
        assert_eq!(got(&mut s), "OverOnLeave");
        // Its own hide and its frame's.
        s.run("t:Hide() t:Hide() t:Show() f:Hide() f:Show()").unwrap();
        assert_eq!(
            got(&mut s),
            "OverOnHide OverOnShow UnderOnLeave UnderOnHide OverOnHide UnderOnShow OverOnShow"
        );
    }

    #[test]
    fn a_frame_passes_clicks_on_and_scripts_click() {
        let mut s = vm(
            r#"
            local function button(name, parent)
                local b = CreateFrame("Button", name, parent)
                b:SetPoint("BOTTOMLEFT", nil, "BOTTOMLEFT", 0, 0) b:SetWidth(100) b:SetHeight(100)
                b:SetScript("OnClick", function() table.insert(got, name) end)
                return b
            end
            a = button("A", UIParent)
            b = button("B", a)
            b:SetPropagateMouseClicks(true)
            m = CreateFrame("Frame")
            m:RegisterEvent("GLOBAL_REGION_MOUSE_DOWN")
            m:SetScript("OnEvent", function() table.insert(got, "to " .. arg1:GetName()) end)
        "#,
        );
        s.mouse_move(50.0, 50.0);
        s.mouse_button_to(50.0, 50.0, "LeftButton", true);
        s.mouse_button_to(50.0, 50.0, "LeftButton", false);
        assert_eq!(got(&mut s), "to B B A");
        s.run("a:MouseDown() a:MouseUp()").unwrap();
        assert_eq!(got(&mut s), "A");
    }

    #[test]
    fn an_object_knows_where_it_was_made() {
        let mut s = vm("");
        s.run("\n\nf = CreateFrame('Frame')\nt = f:CreateTexture()").unwrap();
        let at = |s: &mut UiScript, o: &str| {
            s.eval::<String>(&format!("return {o}:GetSourceLocation() or 'none'")).unwrap()
        };
        assert!(at(&mut s, "f").ends_with(":3"), "{}", at(&mut s, "f"));
        assert!(at(&mut s, "t").ends_with(":4"));
    }
}
