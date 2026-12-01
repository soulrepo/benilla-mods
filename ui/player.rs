//! The player and unit state ClassicAPI's globals read that only the app holds: movement flags,
//! shapeshift form, outdoors, unit speeds, the left/right modifier keys; and the clipboard
//! `CopyToClipboard` writes. The app half (`app/player.rs`) publishes and drains them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;

use mlua::{Lua, MultiValue, Value};

pub static MOVE_FLAGS: AtomicU32 = AtomicU32::new(0);
pub static FORM: AtomicU8 = AtomicU8::new(0);
pub static OUTDOORS: AtomicBool = AtomicBool::new(true);
pub static STEALTHED: AtomicBool = AtomicBool::new(false);
pub static MOUNTED: AtomicBool = AtomicBool::new(false);
/// Bit 1 left shift, 2 right shift, 4 left ctrl, 8 right ctrl, 16 left alt, 32 right alt.
pub static KEYS: AtomicU8 = AtomicU8::new(0);
/// guid -> (current, run, swim), yards a second.
pub static SPEEDS: Mutex<Option<HashMap<u64, [f32; 3]>>> = Mutex::new(None);
pub static CLIPBOARD: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_player_state() -> moveFlags, form, outdoors, stealthed, mounted
    g.set(
        "__classicapi_player_state",
        lua.create_function(|_, ()| {
            Ok((
                MOVE_FLAGS.load(Relaxed),
                FORM.load(Relaxed),
                OUTDOORS.load(Relaxed),
                STEALTHED.load(Relaxed),
                MOUNTED.load(Relaxed),
            ))
        })?,
    )?;
    g.set("__classicapi_keys", lua.create_function(|_, ()| Ok(KEYS.load(Relaxed)))?)?;
    // __classicapi_unit_speed(token) -> current, run, swim (nothing for an unknown unit)
    g.set(
        "__classicapi_unit_speed",
        lua.create_function(|lua, token: String| {
            let guid = {
                let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &token).ok().flatten()
            };
            let Some(guid) = guid else { return Ok(MultiValue::new()) };
            let s = SPEEDS.lock().ok().and_then(|m| m.as_ref()?.get(&guid).copied());
            Ok(match s {
                Some([c, r, w]) => MultiValue::from_vec(vec![
                    Value::Number(f64::from(c)),
                    Value::Number(f64::from(r)),
                    Value::Number(f64::from(w)),
                ]),
                None => MultiValue::new(),
            })
        })?,
    )?;
    g.set(
        "__classicapi_clipboard",
        lua.create_function(|_, text: String| {
            if let Ok(mut c) = CLIPBOARD.lock() {
                *c = Some(text);
            }
            Ok(())
        })?,
    )?;
    Ok(())
}
