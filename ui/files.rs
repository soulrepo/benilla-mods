//! nampower's file and quest-id helpers (SCRIPTS.md "Utility Functions", `nampower/file_scripts.cpp`
//! and `nampower/quest.cpp`): `WriteCustomFile`, `ReadCustomFile`, `CustomFileExists`,
//! `ExecuteCustomLuaFile`, `GetQuestLogQuestIds` and `GetQuestDialogQuestId`, with the DLL's own
//! checks and error texts. `CustomData` is the folder beside the client, here the benilla home's.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Value};

use crate::script::Model;

static CUSTOM_DIR: OnceLock<PathBuf> = OnceLock::new();
/// The quest id of the questgiver dialog showing (detail, progress or reward), 0 for none: the
/// app half sets it at each panel's packet.
pub static QUEST_DIALOG_ID: AtomicU32 = AtomicU32::new(0);

pub fn set_custom_dir(dir: PathBuf) {
    let _ = CUSTOM_DIR.set(dir);
}

const BAD_NAME: &str = "Invalid or empty filename (must not contain: < > : \" / \\ | ?*)";
const OUTSIDE: &str = "Invalid filename/path (must remain inside CustomData).";

fn rt(msg: &str) -> mlua::Error {
    mlua::Error::runtime(msg)
}

/// `lua_isstring`: a string or a number.
fn str_arg(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.to_string_lossy().to_string()),
        Value::Integer(i) => Some(i.to_string()),
        Value::Number(n) => Some(if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", *n as i64) } else { n.to_string() }),
        _ => None,
    }
}

/// `IsValidFilename` then `ResolveValidatedPath`: a plain name inside the folder.
fn path_of(name: &str) -> mlua::Result<PathBuf> {
    if name.is_empty() || name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']) {
        return Err(rt(BAD_NAME));
    }
    // ".." and "." resolve to the folder or above it: outside.
    if name == "." || name == ".." {
        return Err(rt(OUTSIDE));
    }
    // The folder beside the client; with no home (a harness), the working folder's, as the DLL's
    // relative "CustomData".
    let dir = CUSTOM_DIR.get().cloned().unwrap_or_else(|| PathBuf::from("CustomData"));
    Ok(dir.join(name))
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "WriteCustomFile",
        lua.create_function(|_, args: MultiValue| {
            const USAGE: &str = "Usage: WriteCustomFile(filename, content, [mode])";
            let a: Vec<Value> = args.into_iter().collect();
            if a.len() < 2 || a.len() > 3 {
                return Err(rt(USAGE));
            }
            let (Some(name), Some(content)) = (str_arg(a.first()), str_arg(a.get(1))) else {
                return Err(rt(USAGE));
            };
            let path = path_of(&name)?;
            let mode = match a.get(2) {
                None => 'w',
                Some(v) => {
                    let m = str_arg(Some(v)).ok_or_else(|| rt(USAGE))?;
                    let mut c = m.chars();
                    match (c.next(), c.next()) {
                        (Some(ch), None) => ch,
                        _ => return Err(rt("WriteCustomFile: mode must be 'w', 'b', or 'a'")),
                    }
                }
            };
            if !matches!(mode, 'w' | 'a' | 'b') {
                return Err(rt("WriteCustomFile: mode must be 'w', 'b', or 'a'"));
            }
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|_| rt("Failed to create output directory."))?;
            }
            if mode == 'a' {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
                    .map_err(|_| rt("Failed to open file for writing."))?;
                f.write_all(content.as_bytes()).map_err(|_| rt("Failed to write file."))?;
            } else {
                // A temp file and a rename, so a failed write keeps the old file.
                let tmp = path.with_file_name(format!("{name}.tmp"));
                std::fs::write(&tmp, content.as_bytes()).map_err(|_| rt("Failed to open temp file for writing."))?;
                std::fs::rename(&tmp, &path).map_err(|_| {
                    let _ = std::fs::remove_file(&tmp);
                    rt("Failed to rename temp file to destination.")
                })?;
            }
            Ok(())
        })?,
    )?;
    g.set(
        "ReadCustomFile",
        lua.create_function(|lua, args: MultiValue| {
            let name = str_arg(args.front()).ok_or_else(|| rt("Usage: ReadCustomFile(filename)"))?;
            let path = path_of(&name)?;
            match std::fs::metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Nil),
                Ok(m) if m.is_file() => {
                    let bytes = std::fs::read(&path).map_err(|_| rt("Failed to open file for reading."))?;
                    Ok(Value::String(lua.create_string(&bytes)?))
                }
                _ => Err(rt("Failed to open file for reading.")),
            }
        })?,
    )?;
    g.set(
        "CustomFileExists",
        lua.create_function(|_, args: MultiValue| {
            let name = str_arg(args.front()).ok_or_else(|| rt("Usage: CustomFileExists(filename)"))?;
            let path = path_of(&name)?;
            match std::fs::metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(_) => Err(rt("CustomFileExists: failed to check file")),
                Ok(m) => Ok(!m.is_dir()),
            }
        })?,
    )?;
    // ExecuteCustomLuaFile(name.lua): the file run as the client runs a WTF file; a missing or
    // failing file reports through the error handler, not to the caller.
    g.set(
        "ExecuteCustomLuaFile",
        lua.create_function(|lua, args: MultiValue| {
            let name = str_arg(args.front()).ok_or_else(|| rt("Usage: ExecuteCustomLuaFile(filename)"))?;
            if name.is_empty() || name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']) {
                return Err(rt(BAD_NAME));
            }
            if !name.to_ascii_lowercase().ends_with(".lua") || !name.contains('.') {
                return Err(rt("ExecuteCustomLuaFile: filename must end with .lua"));
            }
            let path = path_of(&name)?;
            let Ok(src) = std::fs::read(&path) else { return Ok(()) };
            let chunk = format!("@CustomData\\{name}");
            if let Err(e) = lua.load(&src[..]).set_name(chunk).exec() {
                if let Ok(h) = lua.globals().get::<mlua::Function>("geterrorhandler").and_then(|f| f.call::<mlua::Function>(())) {
                    let _ = h.call::<()>(e.to_string());
                }
            }
            Ok(())
        })?,
    )?;
    // GetQuestLogQuestIds([useCopy]): the log's quest ids, headers skipped; the reusable table is
    // refilled in place and its stale tail cleared.
    g.set(
        "GetQuestLogQuestIds",
        lua.create_function(|lua, args: MultiValue| {
            let copy = match args.front() {
                Some(Value::Integer(i)) => *i != 0,
                Some(Value::Number(n)) => (*n as i64) != 0,
                Some(Value::String(s)) => s.to_str().ok().and_then(|s| s.trim().parse::<f64>().ok()).is_some_and(|n| n as i64 != 0),
                _ => false,
            };
            let ids: Vec<u32> = {
                let model = lua.app_data_ref::<Model>().expect("model");
                let rows = &model.quest_log.entries;
                if rows.is_empty() || rows.len() > 256 {
                    Vec::new()
                } else {
                    rows.iter().filter(|r| !r.is_header && r.quest_id > 0).map(|r| r.quest_id).collect()
                }
            };
            let t = if copy {
                lua.create_table()?
            } else {
                match lua.named_registry_value::<Option<mlua::Table>>("nampower_quest_ids")? {
                    Some(t) => t,
                    None => {
                        let t = lua.create_table()?;
                        lua.set_named_registry_value("nampower_quest_ids", &t)?;
                        t
                    }
                }
            };
            let old = t.raw_len();
            for (i, id) in ids.iter().enumerate() {
                t.raw_set(i + 1, *id)?;
            }
            for i in ids.len() + 1..=old {
                t.raw_set(i, Value::Nil)?;
            }
            Ok(t)
        })?,
    )?;
    g.set(
        "GetQuestDialogQuestId",
        lua.create_function(|_, ()| {
            let id = QUEST_DIALOG_ID.load(Relaxed);
            Ok((id != 0).then_some(id))
        })?,
    )?;
    Ok(())
}

/// KEY_DOWN / KEY_UP (`misc_scripts.cpp` EmitKeyEvent): the client's KEY code, the shift (1),
/// ctrl (2) and alt (4) bits, the repeat count (0) and the time in ms; nothing before the player
/// is in the world.
fn key_code(name: &str) -> Option<i64> {
    let n = name.to_ascii_uppercase();
    let b = n.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(i64::from(b[0]));
    }
    if let Some(f) = n.strip_prefix('F').and_then(|d| d.parse::<i64>().ok()) {
        if (1..=12).contains(&f) {
            return Some(767 + f);
        }
    }
    if let Some(d) = n.strip_prefix("NUMPAD").and_then(|d| d.parse::<i64>().ok()) {
        if (0..=9).contains(&d) {
            return Some(257 + d);
        }
    }
    Some(match n.as_str() {
        "SHIFT" | "LSHIFT" | "RSHIFT" => 0,
        "CTRL" | "LCTRL" | "RCTRL" => 1,
        "ALT" | "LALT" | "RALT" => 2,
        "SPACE" => 32,
        "`" => 256,
        "NUMPADPLUS" => 267,
        "NUMPADMINUS" => 268,
        "NUMPADMULTIPLY" => 269,
        "NUMPADDIVIDE" => 270,
        "NUMPADDECIMAL" => 271,
        "=" => 272,
        "-" => 273,
        "[" => 274,
        "]" => 275,
        "/" => 276,
        "\\" => 277,
        ";" => 278,
        "'" => 279,
        "," => 280,
        "." => 281,
        "ESCAPE" => 512,
        "ENTER" => 513,
        "BACKSPACE" => 514,
        "TAB" => 515,
        "LEFT" => 516,
        "UP" => 517,
        "RIGHT" => 518,
        "DOWN" => 519,
        "INSERT" => 520,
        "DELETE" => 521,
        "HOME" => 522,
        "END" => 523,
        "PAGEUP" => 524,
        "PAGEDOWN" => 525,
        "CAPSLOCK" => 526,
        "NUMLOCK" => 527,
        "SCROLLLOCK" => 528,
        "PAUSE" => 529,
        "PRINTSCREEN" => 530,
        _ => return None,
    })
}

fn key_event(lua: &Lua, down: bool, name: &str) {
    let Some(code) = key_code(name) else { return };
    let g = lua.globals();
    let call = |f: &str| -> bool {
        g.get::<mlua::Function>(f)
            .and_then(|f| f.call::<Value>(()))
            .is_ok_and(|v| !matches!(v, Value::Nil | Value::Boolean(false)))
    };
    let in_world = g
        .get::<mlua::Function>("UnitExists")
        .and_then(|f| f.call::<Value>("player"))
        .is_ok_and(|v| !matches!(v, Value::Nil | Value::Boolean(false)));
    if !in_world {
        return;
    }
    let meta = i64::from(call("IsShiftKeyDown")) | (i64::from(call("IsControlKeyDown")) << 1) | (i64::from(call("IsAltKeyDown")) << 2);
    let time = (crate::script::clock::now(lua) * 1000.0) as i64;
    let event = if down { "KEY_DOWN" } else { "KEY_UP" };
    crate::script::tick::fire_event_into(
        lua,
        event,
        vec![
            crate::script::ScriptValue::Int(code),
            crate::script::ScriptValue::Int(meta),
            crate::script::ScriptValue::Int(0),
            crate::script::ScriptValue::Int(time),
        ],
    );
}

pub(crate) fn install_keys() {
    if let Ok(mut h) = crate::script::OCTO_KEY_HOOK.write() {
        *h = Some(key_event);
    }
}
