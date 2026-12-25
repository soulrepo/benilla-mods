//! ClassicAPI's additions to `ScrollingMessageFrame`: `GetNumMessages`, `GetMessageInfo(index)`
//! (index 1 is the oldest line) and `BackFillMessage(text, r, g, b, id, ...)`, which puts a line
//! above the ones already there. pfUI's chat history and chat copy read and restore lines this way.
//!
//! The lines are the stock ring; the values a backfilled line was given after its id are kept in
//! a weak-keyed registry table by frame and text, which is all `GetMessageInfo`'s extras need here
//! (pfUI marks restored history lines with a trailing `true`).

use mlua::{Lua, MultiValue, Table, Value};

use crate::script::messageframe::REG_SCROLLINGMESSAGEFRAME_METHODS;
use crate::script::object::frame_handle_of;
use crate::script::{Model, UiScript};
use crate::widget::{KindState, MessageLine, ScrollingMessageState, Viewport};

const REG_EXTRAS: &str = "__classicapi_smf_extras";

fn with_smf<T>(
    lua: &Lua,
    this: &Table,
    f: impl FnOnce(&mut ScrollingMessageState, Viewport) -> T,
) -> mlua::Result<T> {
    let h = frame_handle_of(lua, this)?;
    let mut model = lua.app_data_mut::<Model>().expect("model app_data");
    let viewport = UiScript::message_viewport(&model, h);
    let frame = model
        .arena
        .frame_mut(h)
        .ok_or_else(|| mlua::Error::runtime("stale frame handle"))?;
    match &mut frame.kind_state {
        KindState::ScrollingMessage(smf) => Ok(f(smf, viewport)),
        _ => Err(mlua::Error::runtime("Wrong object type for member function")),
    }
}

fn num(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Integer(i)) => Some(*i as f64),
        Some(Value::Number(n)) => Some(*n),
        Some(Value::String(s)) => s.to_str().ok()?.trim().parse().ok(),
        _ => None,
    }
}

fn extras_of(lua: &Lua, this: &Table) -> mlua::Result<Table> {
    let store: Table = lua.named_registry_value(REG_EXTRAS)?;
    if let Some(t) = store.raw_get::<Option<Table>>(this.clone())? {
        return Ok(t);
    }
    let t = lua.create_table()?;
    store.raw_set(this.clone(), t.clone())?;
    Ok(t)
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let store = lua.create_table()?;
    let meta = lua.create_table()?;
    meta.set("__mode", "k")?;
    store.set_metatable(Some(meta))?;
    lua.set_named_registry_value(REG_EXTRAS, store)?;

    let m: Table = lua.named_registry_value(REG_SCROLLINGMESSAGEFRAME_METHODS)?;

    m.set(
        "GetNumMessages",
        lua.create_function(|lua, this: Table| with_smf(lua, &this, |smf, _| smf.lines.len()))?,
    )?;

    m.set(
        "GetMessageInfo",
        lua.create_function(|lua, (this, index): (Table, Value)| {
            let Some(i) = num(Some(&index)) else {
                return Err(mlua::Error::runtime("Usage: frame:GetMessageInfo(index)"));
            };
            let i = i as i64;
            let line = with_smf(lua, &this, |smf, _| {
                if i < 1 {
                    return None;
                }
                smf.lines
                    .get(i as usize - 1)
                    .map(|l| (l.text.clone(), l.color, l.id))
            })?;
            let Some((text, c, id)) = line else {
                return Ok(MultiValue::new());
            };
            let mut out = vec![
                Value::String(lua.create_string(&text)?),
                Value::Number(f64::from(c[0]) / 255.0),
                Value::Number(f64::from(c[1]) / 255.0),
                Value::Number(f64::from(c[2]) / 255.0),
                Value::Integer(i64::from(id)),
            ];
            let kept: Option<Table> = extras_of(lua, &this)?.raw_get(text.as_str())?;
            if let Some(kept) = kept {
                let n: i64 = kept.raw_get("n")?;
                for k in 1..=n {
                    out.push(kept.raw_get(k)?);
                }
            }
            Ok(MultiValue::from_iter(out))
        })?,
    )?;

    // __classicapi_remove_messages(frame, { [index] = true }): the lines taken out, the view kept
    // as far off the newest as it was (RemoveMessagesByPredicate).
    lua.globals().set(
        "__classicapi_remove_messages",
        lua.create_function(|lua, (this, gone): (Table, Table)| {
            with_smf(lua, &this, |smf, viewport| {
                let offset = smf.scroll_offset();
                let old: Vec<MessageLine> = smf.lines.drain(..).collect();
                smf.clear_layout(viewport);
                smf.clear_finish();
                for (i, l) in old.into_iter().enumerate() {
                    if gone.raw_get::<bool>(i + 1).unwrap_or(false) {
                        continue;
                    }
                    let color = crate::color::Rgba8::rgba(l.color[0], l.color[1], l.color[2], 255);
                    smf.add_packed(l.text, color, l.id, viewport);
                }
                let back = offset.min(smf.lines.len().saturating_sub(1));
                if back > 0 {
                    smf.set_scroll_from_bottom(back as i32, viewport);
                }
            })
        })?,
    )?;

    // BackFillMessage(text [, r, g, b [, id [, ...]]]): the line goes above the oldest one, and
    // not at all once the ring is full.
    m.set(
        "BackFillMessage",
        lua.create_function(|lua, args: MultiValue| {
            let args: Vec<Value> = args.into_iter().collect();
            let Some(Value::Table(this)) = args.first().cloned() else {
                return Err(mlua::Error::runtime("Usage: frame:BackFillMessage(text [, r, g, b, id])"));
            };
            let text = match args.get(1) {
                Some(Value::String(s)) => s.to_str()?.to_string(),
                Some(Value::Integer(i)) => i.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                _ => return Ok(()),
            };
            let rgb = match (num(args.get(2)), num(args.get(3)), num(args.get(4))) {
                (Some(r), Some(g), Some(b)) => Some([r, g, b]),
                _ => None,
            };
            let id = num(args.get(if rgb.is_some() { 5 } else { 2 })).map_or(0, |n| n.max(0.0) as u32);
            let extras: Vec<Value> = if rgb.is_some() { args.get(6..).unwrap_or(&[]).to_vec() } else { Vec::new() };
            let q = |x: f64| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            let [r, g, b] = rgb.map_or([255, 255, 255], |c| [q(c[0]), q(c[1]), q(c[2])]);
            let added = with_smf(lua, &this, |smf, viewport| {
                if smf.lines.len() >= smf.max_lines {
                    return false;
                }
                let old: Vec<MessageLine> = smf.lines.drain(..).collect();
                smf.clear_layout(viewport);
                smf.clear_finish();
                let mut push = |text: String, color: [u8; 3], id: u32| {
                    smf.add_packed(
                        text,
                        crate::color::Rgba8::rgba(color[0], color[1], color[2], 255),
                        id,
                        viewport,
                    )
                };
                push(text.clone(), [r, g, b], id);
                for l in old {
                    push(l.text, l.color, l.id);
                }
                true
            })?;
            if added && !extras.is_empty() {
                let kept = lua.create_table()?;
                kept.raw_set("n", extras.len())?;
                for (i, v) in extras.into_iter().enumerate() {
                    kept.raw_set(i + 1, v)?;
                }
                extras_of(lua, &this)?.raw_set(text, kept)?;
            }
            Ok(())
        })?,
    )?;
    Ok(())
}
