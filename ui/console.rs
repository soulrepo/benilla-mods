//! ClassicAPI's console functions (`console/Commands.cpp`, `console/Shell.cpp`). The client has no
//! console screen: what they write goes to its log and to the lines `AppendLogToFile` saves.

use std::sync::{Mutex, OnceLock};

use mlua::{Lua, Value};

use crate::script::live::{ask, LiveQuery};

/// A registered command: name, help, category, whether it is a CVar.
pub type Command = (String, String, u32, bool);

/// Every command of the console.
pub struct CommandsNow;
impl LiveQuery for CommandsNow {
    type Answer = Vec<Command>;
}

/// The nine line colours, ARGB (`FUN_00638A60`'s defaults).
const COLORS: [u32; 9] = [
    0xffff_ffff, 0xffff_ffff, 0xff80_8080, 0xffff_0000, 0xffff_ff00, 0xffff_ffff, 0xffff_ffff, 0x80ff_ffff, 0xc000_0000,
];
/// A line's share of the screen's height.
const FONT_HEIGHT: f32 = 0.02;
const KEEP: usize = 4096;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Where the app logs a line, from its start.
pub static LOG: OnceLock<fn(&str)> = OnceLock::new();

/// Write a line to the console.
pub fn write(text: &str) {
    if let Some(log) = LOG.get() {
        log(text);
    }
    let mut lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
    if lines.len() >= KEEP {
        lines.drain(..KEEP / 4);
    }
    lines.push(text.to_owned());
}

/// The lines kept so far, oldest first.
pub fn lines() -> Vec<String> {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Every command, then every CVar.
fn all(lua: &Lua) -> Vec<Command> {
    let mut out = ask(lua, &CommandsNow).unwrap_or_default();
    let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
    let mut rows: Vec<_> = model.cvars.values().map(|s| (s.seq, s.name.clone())).collect();
    rows.sort();
    out.extend(rows.into_iter().map(|(_, name)| (name, String::new(), 5, true)));
    out
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.to_string_lossy()),
        Value::Number(n) => Some(format!("{n}")),
        Value::Integer(n) => Some(format!("{n}")),
        _ => None,
    }
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "ConsoleGetAllCommands",
        lua.create_function(|lua, ()| {
            let out = lua.create_table()?;
            for (i, (name, help, category, cvar)) in all(lua).into_iter().enumerate() {
                let t = lua.create_table()?;
                t.set("command", name)?;
                t.set("help", help)?;
                t.set("category", category)?;
                t.set("commandType", i32::from(!cvar))?;
                t.set("scriptContents", "")?;
                t.set("scriptParameters", "")?;
                out.set(i + 1, t)?;
            }
            Ok(out)
        })?,
    )?;
    g.set(
        "ConsolePrintAllMatchingCommands",
        lua.create_function(|lua, prefix: Value| {
            let Some(prefix) = text(&prefix).filter(|p| !p.is_empty()) else { return Ok(()) };
            let prefix = prefix.to_ascii_lowercase();
            for (name, ..) in all(lua) {
                if name.to_ascii_lowercase().starts_with(&prefix) {
                    write(&name);
                }
            }
            Ok(())
        })?,
    )?;
    // The colour picks how the console screen draws the line; the log has none.
    g.set(
        "ConsoleEcho",
        lua.create_function(|_, line: Value| {
            if let Some(line) = text(&line) {
                write(&line);
            }
            Ok(())
        })?,
    )?;
    g.set(
        "ConsoleAddMessage",
        lua.create_function(|_, line: Value| {
            let Some(line) = text(&line) else {
                return Err(mlua::Error::RuntimeError("Usage: ConsoleAddMessage(string)".into()));
            };
            if !line.is_empty() {
                write(&line);
            }
            Ok(())
        })?,
    )?;
    g.set("ConsoleIsActive", lua.create_function(|_, ()| Ok(false))?)?;
    g.set(
        "ConsoleGetColorFromType",
        lua.create_function(|_, kind: Value| {
            let kind = text(&kind).and_then(|t| t.trim().parse::<f64>().ok()).map(|n| n as i64);
            let c = kind.and_then(|k| usize::try_from(k).ok()).and_then(|k| COLORS.get(k));
            let Some(c) = c else { return Ok(mlua::MultiValue::from_iter([Value::Nil])) };
            let part = |shift: u32| Value::Number(f64::from((c >> shift) & 0xff) / 255.0);
            Ok(mlua::MultiValue::from_iter([part(16), part(8), part(0), part(24)]))
        })?,
    )?;
    g.set("ConsoleGetFontHeight", lua.create_function(|_, ()| Ok(f64::from(FONT_HEIGHT)))?)?;
    // The key that opens a console screen, which there is none of.
    g.set("SetConsoleKey", lua.create_function(|_, _key: Value| Ok(()))?)?;
    Ok(())
}
