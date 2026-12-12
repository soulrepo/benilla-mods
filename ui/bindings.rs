//! The later clients' key bindings the DLL puts over the 1.12 binding manager
//! (`src/bindings/Api.cpp`, `Command.cpp`): the override and direct-action setters,
//! `GetBindingByKey`, and the virtual click of a `CLICK frame:button` binding. The table and the
//! lookup are the core's (`keybind.rs`); spells, items and macros run in `bindings.lua`.

use mlua::{Function, Lua, Table, Value};

use crate::script::binding_abi::{bool_or_default, optional_string};
use crate::script::pointer::DOUBLE_CLICK_SECS;
use crate::script::{button, event, keybind, protected, Model};
use crate::widget::{ButtonState, ButtonVisualState, FrameHandle, KindState};

fn model_mut(lua: &Lua) -> mlua::AppDataRefMut<'_, Model> {
    lua.app_data_mut::<Model>().expect("model app_data")
}

fn record(lua: &Lua, ran: mlua::Result<()>) {
    if let Err(e) = ran {
        model_mut(lua).record_lua_error(&e);
    }
}

/// The name a click fires for a button name (`MaskForButtonName`, then the firer's own names):
/// one of the five, else `UNKNOWN`.
fn click_name(name: &str) -> &'static str {
    const NAMES: [&str; 5] = ["LeftButton", "RightButton", "MiddleButton", "Button4", "Button5"];
    NAMES
        .iter()
        .enumerate()
        .find(|(i, n)| {
            name.eq_ignore_ascii_case(n) || name.eq_ignore_ascii_case(&format!("Button{}", i + 1))
        })
        .map_or("UNKNOWN", |(_, n)| n)
}

/// A live button's state and whether it is registered for any press and any release.
fn button_of(model: &Model, h: FrameHandle) -> Option<(ButtonVisualState, bool, bool)> {
    let KindState::Button(bs) = &model.arena.frame(h)?.kind_state else {
        return None;
    };
    let any = |edge: &str| {
        bs.registered_clicks.iter().any(|c| {
            c.len() > edge.len()
                && c.get(c.len() - edge.len()..).is_some_and(|e| e.eq_ignore_ascii_case(edge))
                && click_name(&c[..c.len() - edge.len()]) != "UNKNOWN"
        })
    };
    Some((bs.button_state(), any("Down"), any("Up")))
}

/// `CSimpleButton::OnLayerMouseDown`/`Up` with a button name (`VirtualMouseDown`, `VirtualMouseUp`):
/// no hit test; the frame's `OnMouseDown`/`OnMouseUp` gets `name` as given, then a Button clicks
/// for any press or release it is registered for and takes its state. The world frame and a name
/// that is no frame's do nothing. Whether a frame took it.
fn virtual_click(lua: &Lua, frame: &Table, name: &str, down: bool) -> mlua::Result<bool> {
    let Ok(h) = crate::script::object::frame_handle_of(lua, frame) else {
        return Ok(false);
    };
    let id = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        let world = model
            .arena
            .frame(h)
            .is_none_or(|f| f.kind == crate::widget::FrameKind::WorldFrame);
        match model.frame_to_id.get(&h) {
            Some(&id) if !world => id,
            _ => return Ok(false),
        }
    };
    let arg = Value::String(lua.create_string(name)?);
    let script = if down { "OnMouseDown" } else { "OnMouseUp" };
    record(lua, event::fire_widget_handler(lua, id, script, vec![arg]));
    // Read after the script, which may have disabled the button or cleared the press.
    let state = button_of(&lua.app_data_ref::<Model>().expect("model app_data"), h);
    let Some((state, on_down, on_up)) = state else {
        return Ok(true);
    };
    let click = click_name(name);
    if down {
        if state == ButtonVisualState::Disabled {
            return Ok(true);
        }
        if on_down {
            let _click = protected::raise(lua, protected::Event::Click);
            button::click_button(lua, id, click, false);
        }
        button::edge(&mut model_mut(lua), h, ButtonState::on_mouse_down);
        return Ok(true);
    }
    if state != ButtonVisualState::Pushed {
        return Ok(true);
    }
    if on_up {
        let _click = protected::raise(lua, protected::Event::Click);
        let (double, now) = {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let double = model.scripts.get(&h).is_some_and(|s| s.contains("OnDoubleClick"))
                && model.last_click.get(&h).is_some_and(|&t| model.now - t <= DOUBLE_CLICK_SECS);
            (double, model.now)
        };
        if double {
            let arg = Value::String(lua.create_string(click)?);
            record(lua, event::fire_widget_handler(lua, id, "OnDoubleClick", vec![arg]));
        } else {
            button::click_button(lua, id, click, false);
        }
        let mut model = model_mut(lua);
        if model.arena.frame(h).is_some() {
            if double {
                model.last_click.remove(&h);
            } else {
                model.last_click.insert(h, now);
            }
        }
    }
    button::edge(&mut model_mut(lua), h, ButtonState::on_mouse_up);
    Ok(true)
}

/// `CLICK name:button`'s command text; the button is the left one unless named.
fn click_command(button: &str, mouse: &Value, lua: &Lua) -> String {
    let mouse = optional_string(lua, mouse).unwrap_or_else(|| "LeftButton".to_owned());
    format!("CLICK {button}:{mouse}")
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let usage = |line: &'static str| move || mlua::Error::runtime(line);

    // SetBindingSpell/Item/Macro(key, x) and SetBindingClick(key, button[, mouseButton]): the
    // stock SetBinding with the direct action as the command, so it is saved with the set.
    for (name, prefix, line) in [
        ("SetBindingSpell", "SPELL ", "Usage: SetBindingSpell(\"KEY\", \"spellname\")"),
        ("SetBindingItem", "ITEM ", "Usage: SetBindingItem(\"KEY\", \"itemname\")"),
        ("SetBindingMacro", "MACRO ", "Usage: SetBindingMacro(\"KEY\", \"macroname\"|macroid)"),
        (
            "SetBindingClick",
            "CLICK ",
            "Usage: SetBindingClick(\"KEY\", \"buttonName\"[, \"mouseButton\"])",
        ),
    ] {
        g.set(
            name,
            lua.create_function(move |lua, (key, what, mouse): (Value, Value, Value)| {
                let key = optional_string(lua, &key).ok_or_else(usage(line))?;
                let what = optional_string(lua, &what).ok_or_else(usage(line))?;
                let command = if prefix == "CLICK " {
                    click_command(&what, &mouse, lua)
                } else {
                    format!("{prefix}{what}")
                };
                lua.globals().get::<Function>("SetBinding")?.call::<Value>((key, command))
            })?,
        )?;
    }

    // SetOverrideBinding(owner, isPriority, key[, command]) and its Spell, Item, Macro and Click
    // forms: unsaved bindings a frame owns, over the saved ones while they stand (the core's
    // `KeybindState::octo_set_override`). No UPDATE_BINDINGS: pfUI rebuilds its overrides on it.
    for (name, prefix, line) in [
        (
            "SetOverrideBinding",
            "",
            "Usage: SetOverrideBinding(owner, isPriority, \"KEY\"[, \"COMMAND\"])",
        ),
        (
            "SetOverrideBindingSpell",
            "SPELL ",
            "Usage: SetOverrideBindingSpell(owner, isPriority, \"KEY\", \"spellname\")",
        ),
        (
            "SetOverrideBindingItem",
            "ITEM ",
            "Usage: SetOverrideBindingItem(owner, isPriority, \"KEY\", \"itemname\")",
        ),
        (
            "SetOverrideBindingMacro",
            "MACRO ",
            "Usage: SetOverrideBindingMacro(owner, isPriority, \"KEY\", \"macroname\"|macroid)",
        ),
        (
            "SetOverrideBindingClick",
            "CLICK ",
            "Usage: SetOverrideBindingClick(owner, isPriority, \"KEY\", \"buttonName\"[, \"mouseButton\"])",
        ),
    ] {
        g.set(
            name,
            lua.create_function(
                move |lua, (owner, priority, key, what, mouse): (Value, Value, Value, Value, Value)| {
                    let owner = match &owner {
                        Value::Table(t) => crate::script::object::decode_id(t).ok(),
                        _ => None,
                    }
                    .ok_or_else(usage(line))?;
                    let key = optional_string(lua, &key).ok_or_else(usage(line))?;
                    let what = optional_string(lua, &what);
                    let command = match (prefix, what) {
                        ("", what) => what,
                        (_, None) => return Err(usage(line)()),
                        ("CLICK ", Some(what)) => Some(click_command(&what, &mouse, lua)),
                        (_, Some(what)) => Some(format!("{prefix}{what}")),
                    };
                    let priority = bool_or_default(Some(&priority), false);
                    model_mut(lua).keybinds.octo_set_override(owner, priority, &key, command.as_deref());
                    Ok(())
                },
            )?,
        )?;
    }
    g.set(
        "ClearOverrideBindings",
        lua.create_function(move |lua, owner: Value| {
            let owner = match &owner {
                Value::Table(t) => crate::script::object::decode_id(t).ok(),
                _ => None,
            }
            .ok_or_else(usage("Usage: ClearOverrideBindings(owner)"))?;
            model_mut(lua).keybinds.octo_clear_overrides(owner);
            Ok(())
        })?,
    )?;

    // GetBindingByKey(key): the command a press of `key` runs, nothing for none.
    g.set(
        "GetBindingByKey",
        lua.create_function(move |lua, key: Value| {
            let key = optional_string(lua, &key)
                .ok_or_else(usage("Usage: GetBindingByKey(\"action\"[, mode])"))?;
            Ok(model_mut(lua).keybinds.octo_by_key(&key))
        })?,
    )?;

    // The runner of a key's direct action: CLICK on the press and the release, the rest on the
    // release, as 4.3.4's ExecKey runs them.
    let run = lua.create_function(|lua, (command, down): (String, bool)| {
        let Some((kind, what)) = command.split_once(' ') else {
            return Ok(false);
        };
        if kind.eq_ignore_ascii_case("CLICK") {
            let Some((name, button)) = what.split_once(':') else {
                return Ok(false);
            };
            let found = lua.globals().get::<Function>("GetClickFrame")?.call::<Value>(name)?;
            let Value::Table(frame) = found else { return Ok(false) };
            return virtual_click(lua, &frame, button, down);
        }
        if !down {
            let run = lua.globals().get::<Function>("__classicapi_direct")?;
            record(lua, run.call::<()>((kind.to_ascii_uppercase(), what)));
        }
        Ok(true)
    })?;
    lua.set_named_registry_value(keybind::OCTO_DIRECT, run)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::script::UiScript;

    fn vm(lua: &str) -> UiScript {
        let s = UiScript::new().unwrap();
        s.run(lua).unwrap();
        s
    }

    /// The command dispatch holds for `key`.
    fn held(s: &UiScript, key: &str) -> Option<String> {
        s.binding_keys().into_iter().find(|(k, _)| k == key).map(|(_, c)| c)
    }

    #[test]
    fn a_click_binding_presses_and_releases_the_button() {
        let s = vm(
            r#"
            LOG = ""
            b = CreateFrame("Button", "WheelButton", UIParent)
            b:RegisterForClicks("AnyUp")
            b:SetScript("OnMouseDown", function() LOG = LOG .. "down:" .. arg1 .. " " end)
            b:SetScript("OnMouseUp", function() LOG = LOG .. "up:" .. arg1 .. " " end)
            b:SetScript("OnClick", function()
                LOG = LOG .. "click:" .. arg1 .. (IsAltKeyDown() and "+alt " or " ")
            end)
            owner = CreateFrame("Frame", nil, UIParent)
            SetOverrideBindingClick(owner, false, "ALT-MOUSEWHEELUP", "WheelButton", "w3")
            SetOverrideBindingClick(owner, false, "MOUSEWHEELUP", "WheelButton")
        "#,
        );
        s.model_mut().modifiers = (false, false, true);
        let wheel = held(&s, "ALT-MOUSEWHEELUP").unwrap();
        assert!(s.execute_binding(&wheel, true).unwrap());
        assert_eq!(s.eval::<String>("return WheelButton:GetButtonState()").unwrap(), "PUSHED");
        assert!(s.execute_binding(&wheel, false).unwrap());
        assert_eq!(
            s.eval::<String>("return LOG").unwrap(),
            "down:w3 up:w3 click:UNKNOWN ",
            "the key's own Alt reads as up, and the click names no engine button"
        );
        assert!(s.eval::<bool>("return IsAltKeyDown() == 1").unwrap(), "held again after");
        let plain = held(&s, "MOUSEWHEELUP").unwrap();
        s.run("LOG = '' WheelButton:RegisterForClicks('AnyDown')").unwrap();
        s.execute_binding(&plain, true).unwrap();
        s.execute_binding(&plain, false).unwrap();
        assert_eq!(
            s.eval::<String>("return LOG").unwrap(),
            "down:LeftButton click:LeftButton+alt up:LeftButton "
        );
        // RunBinding is no key: it knows no direct action.
        s.run("LOG = '' RunBinding('CLICK WheelButton:LeftButton')").unwrap();
        assert_eq!(s.eval::<String>("return LOG").unwrap(), "");
    }

    #[test]
    fn the_newest_priority_override_stands_and_goes_with_its_owner() {
        let s = vm(
            r#"
            a = CreateFrame("Frame") b = CreateFrame("Frame")
            SetBindingSpell("ALT-1", "Fire Blast")
            SetOverrideBindingMacro(a, true, "ALT-1", 3)
            SetOverrideBindingItem(b, nil, "ALT-1", "Hearthstone")
        "#,
        );
        let eval = |l: &str| s.eval::<Option<String>>(&format!("return {l}")).unwrap();
        assert_eq!(eval("GetBindingAction('ALT-1')").as_deref(), Some("SPELL Fire Blast"));
        assert_eq!(eval("GetBindingAction('ALT-1', true)").as_deref(), Some("MACRO 3"));
        assert_eq!(eval("GetBindingByKey('ALT-SHIFT-1')").as_deref(), Some("MACRO 3"));
        s.run("ClearOverrideBindings(a)").unwrap();
        assert_eq!(eval("GetBindingByKey('ALT-1')").as_deref(), Some("ITEM Hearthstone"));
        s.run("ClearOverrideBindings(b)").unwrap();
        assert_eq!(eval("GetBindingByKey('ALT-1')").as_deref(), Some("SPELL Fire Blast"));
        s.run("SetOverrideBinding(b, nil, 'ALT-1', 'NOSUCHCOMMAND')").unwrap();
        assert_eq!(eval("GetBindingByKey('ALT-1')"), None, "an unknown override frees the key");
        let err = s.run("SetOverrideBindingClick(b, nil, 'ALT-1')").unwrap_err().to_string();
        assert!(err.contains("Usage: SetOverrideBindingClick(owner, isPriority"), "{err}");
    }

    #[test]
    fn a_spell_binding_casts_on_the_release() {
        let s = vm(
            r#"
            CAST = "" CastSpellByName = function(n, u) CAST = CAST .. n .. "@" .. tostring(u) .. " " end
            SetBindingSpell("SHIFT-F", "Frostbolt")
        "#,
        );
        let key = held(&s, "SHIFT-F").unwrap();
        s.execute_binding(&key, true).unwrap();
        assert_eq!(s.eval::<String>("return CAST").unwrap(), "");
        s.execute_binding(&key, false).unwrap();
        s.model_mut().modifiers = (false, false, true);
        s.execute_binding(&key, false).unwrap();
        assert_eq!(s.eval::<String>("return CAST").unwrap(), "Frostbolt@nil Frostbolt@player ");
    }

    #[test]
    fn modified_clicks_read_and_take_their_bindings() {
        let s = vm("");
        let eval = |l: &str| s.eval::<Option<String>>(&format!("return {l}")).unwrap();
        assert_eq!(eval("GetModifiedClick('chatlink')").as_deref(), Some("SHIFT-BUTTON1"));
        assert_eq!(eval("GetModifiedClick('FOCUSCAST')").as_deref(), Some("NONE"));
        assert_eq!(eval("GetModifiedClick('NOSUCH')"), None);
        s.run("SetModifiedClick('FOCUSCAST', 'lctrl-shift')").unwrap();
        assert_eq!(eval("GetModifiedClick('FOCUSCAST')").as_deref(), Some("LCTRL-SHIFT"));
        let err = s.run("SetModifiedClick('FOCUSCAST', 'SUPER-X')").unwrap_err().to_string();
        assert!(err.contains("Unknown action (FOCUSCAST) or binding (SUPER-X)"), "{err}");
        s.run("SaveBindings(1) SetModifiedClick('FOCUSCAST', 'ALT') LoadBindings(1)").unwrap();
        assert_eq!(eval("GetModifiedClick('FOCUSCAST')").as_deref(), Some("LCTRL-SHIFT"));
        s.run("LoadBindings(0)").unwrap();
        assert_eq!(eval("GetModifiedClick('FOCUSCAST')").as_deref(), Some("NONE"));
        s.model_mut().modifiers = (true, false, false);
        assert!(s.eval::<bool>("return IsModifiedClick('SHIFT') == 1 and IsModifiedClick() == 1 and IsModifiedClick('SPLITSTACK') == 1 and IsModifiedClick('SELFCAST') == nil and IsModifiedClick('CHATLINK') == 1").unwrap());
    }
}
