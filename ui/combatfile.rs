//! The combat log file's UI half (docs/API.md "Combat log file"): `combatlog.lua` hands each
//! entry, as a Classic Era log line, to `__classicapi_clog_line` while combat logging is on and
//! `classicCombatLogging` is 1; `__classicapi_clog_start` starts a new file. The app half
//! (`app/combatfile.rs`) writes them.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

use mlua::Lua;

pub static START: AtomicBool = AtomicBool::new(false);
pub static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "__classicapi_clog_start",
        lua.create_function(|_, ()| {
            START.store(true, Relaxed);
            Ok(())
        })?,
    )?;
    g.set(
        "__classicapi_clog_line",
        lua.create_function(|_, line: String| {
            if let Ok(mut l) = LINES.lock() {
                if l.len() < 100_000 {
                    l.push(line);
                }
            }
            Ok(())
        })?,
    )?;
    Ok(())
}
