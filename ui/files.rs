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
static IMPORTS_DIR: OnceLock<PathBuf> = OnceLock::new();
/// The quest id of the questgiver dialog showing (detail, progress or reward), 0 for none: the
/// app half sets it at each panel's packet.
pub static QUEST_DIALOG_ID: AtomicU32 = AtomicU32::new(0);

/// `CustomData`, the folder beside the client: the benilla home's (app half).
pub fn set_custom_dir(dir: PathBuf) {
    let _ = CUSTOM_DIR.set(dir);
}

/// `Imports`, beside `CustomData`: the same folder SuperWoW's pair uses (superwow mod).
pub fn set_imports_dir(dir: PathBuf) {
    let _ = IMPORTS_DIR.set(dir);
}

const BAD_NAME: &str = "Invalid or empty filename (must not contain: < > : \" / \\ | ?*)";

fn rt(msg: &str) -> mlua::Error {
    mlua::Error::runtime(msg)
}

/// The two folders the DLL reads and writes, by the relative names it passes Windows.
#[derive(Clone, Copy)]
enum Base {
    CustomData,
    Imports,
}

impl Base {
    fn name(self) -> &'static str {
        match self {
            Base::CustomData => "CustomData",
            Base::Imports => "Imports",
        }
    }

    /// With no home (a harness), the working folder's, as the DLL's relative name.
    fn dir(self) -> PathBuf {
        let cell = match self {
            Base::CustomData => &CUSTOM_DIR,
            Base::Imports => &IMPORTS_DIR,
        };
        cell.get().cloned().unwrap_or_else(|| PathBuf::from(self.name()))
    }

    fn outside(self) -> mlua::Error {
        rt(&format!("Invalid filename/path (must remain inside {}).", self.name()))
    }
}

/// `lua_isstring` then `lua_tostring`: a string or a number (written as Lua writes it), as bytes.
fn bytes_arg(lua: &Lua, v: Option<&Value>) -> mlua::Result<Option<Vec<u8>>> {
    match v {
        Some(v @ (Value::String(_) | Value::Integer(_) | Value::Number(_))) => {
            Ok(lua.coerce_string(v.clone())?.map(|s| s.as_bytes().to_vec()))
        }
        _ => Ok(None),
    }
}

/// A C string: what `lua_tostring` hands the DLL stops at the first NUL.
fn c_str(mut b: Vec<u8>) -> Vec<u8> {
    if let Some(n) = b.iter().position(|&c| c == 0) {
        b.truncate(n);
    }
    b
}

fn str_arg(lua: &Lua, v: Option<&Value>) -> mlua::Result<Option<String>> {
    Ok(bytes_arg(lua, v)?.map(|b| String::from_utf8_lossy(&c_str(b)).into_owned()))
}

/// `IsValidFilename`: not empty, none of `< > : " / \ | ? *`.
fn check_name(name: &str) -> mlua::Result<()> {
    if name.is_empty() || name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']) {
        return Err(rt(BAD_NAME));
    }
    Ok(())
}

/// `ResolveValidatedPath`: `<base>\<name>[.txt]` through `GetFullPathNameW`, which drops a last
/// component's trailing dots and spaces; a name that is nothing else (`.`, `..`, `. .`) lands on
/// the folder itself or above it, which the prefix test refuses.
fn resolve(base: Base, name: &str, force_txt: bool) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let file = if force_txt { format!("{name}.txt") } else { name.to_string() };
    let file = file.trim_end_matches(['.', ' ']);
    (!file.is_empty()).then(|| base.dir().join(file))
}

/// `ReadFileFromDirectory`: a missing file is nil; the file comes through an `std::ifstream`
/// opened in text mode (CR LF read as LF, a Ctrl-Z ends it) and `lua_pushstring` (to its first NUL).
fn read_file(lua: &Lua, base: Base, name: &str, force_txt: bool) -> mlua::Result<Value> {
    let path = resolve(base, name, force_txt).ok_or_else(|| base.outside())?;
    match std::fs::metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Value::Nil),
        Ok(m) if !m.is_dir() => {}
        _ => return Err(rt("Failed to open file for reading.")),
    }
    let raw = std::fs::read(&path).map_err(|_| rt("Failed to open file for reading."))?;
    let mut text = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            0x1a => break,
            b'\r' if raw.get(i + 1) == Some(&b'\n') => {}
            c => text.push(c),
        }
        i += 1;
    }
    Ok(Value::String(lua.create_string(c_str(text))?))
}

/// `WriteFileToDirectory`: the folder made (one level, as `CreateDirectoryW`), the path checked,
/// then the mode. `w` and `b` write a temp file and rename it over the old one; `a` appends. `w`
/// and `a` are text-mode streams, which write each LF as CR LF; `b` writes the bytes as given.
fn write_file(base: Base, name: &str, force_txt: bool, mode: u8, content: &[u8]) -> mlua::Result<()> {
    let dir = base.dir();
    match std::fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(rt("Failed to create output directory.")),
    }
    let path = resolve(base, name, force_txt).ok_or_else(|| base.outside())?;
    if !matches!(mode, b'w' | b'a' | b'b') {
        return Err(rt("WriteCustomFile: mode must be 'w', 'b', or 'a'"));
    }
    let data: Vec<u8> = if mode == b'b' {
        content.to_vec()
    } else {
        let mut d = Vec::with_capacity(content.len() + content.len() / 16);
        for &c in content {
            if c == b'\n' {
                d.push(b'\r');
            }
            d.push(c);
        }
        d
    };
    use std::io::Write;
    if mode == b'a' {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|_| rt("Failed to open file for writing."))?;
        f.write_all(&data).map_err(|_| rt("Failed to write file."))?;
        return Ok(());
    }
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut f = std::fs::File::create(&tmp).map_err(|_| rt("Failed to open temp file for writing."))?;
    if f.write_all(&data).is_err() {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(rt("Failed to write temp file."));
    }
    drop(f);
    std::fs::rename(&tmp, &path).map_err(|_| {
        let _ = std::fs::remove_file(&tmp);
        rt("Failed to rename temp file to destination.")
    })
}

/// The file functions both VMs get (`Player_LoadScriptFunctions` and `Glue_LoadScriptFunctions`
/// hooks): `WriteCustomFile`, `ReadCustomFile`, `CustomFileExists`, `ImportFile`, `ExportFile`,
/// `ExecuteCustomLuaFile`. nampower registers them after the client's own tables, so its
/// `ImportFile`/`ExportFile` are the ones addons see, not SuperWoW's.
fn install_files(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "WriteCustomFile",
        lua.create_function(|lua, args: MultiValue| {
            const USAGE: &str = "Usage: WriteCustomFile(filename, content, [mode])";
            let a: Vec<Value> = args.into_iter().collect();
            if a.len() < 2 || a.len() > 3 {
                return Err(rt(USAGE));
            }
            let (Some(name), Some(content)) = (str_arg(lua, a.first())?, bytes_arg(lua, a.get(1))?) else {
                return Err(rt(USAGE));
            };
            check_name(&name)?;
            let mut mode = b'w';
            if a.len() == 3 {
                let m = bytes_arg(lua, a.get(2))?.ok_or_else(|| rt(USAGE))?;
                let m = c_str(m);
                if m.len() != 1 {
                    return Err(rt("WriteCustomFile: mode must be 'w', 'b', or 'a'"));
                }
                mode = m[0];
            }
            write_file(Base::CustomData, &name, false, mode, &c_str(content))
        })?,
    )?;
    g.set(
        "ReadCustomFile",
        lua.create_function(|lua, args: MultiValue| {
            let name = str_arg(lua, args.front())?.ok_or_else(|| rt("Usage: ReadCustomFile(filename)"))?;
            check_name(&name)?;
            read_file(lua, Base::CustomData, &name, false)
        })?,
    )?;
    g.set(
        "CustomFileExists",
        lua.create_function(|lua, args: MultiValue| {
            let name = str_arg(lua, args.front())?.ok_or_else(|| rt("Usage: CustomFileExists(filename)"))?;
            check_name(&name)?;
            let path = resolve(Base::CustomData, &name, false).ok_or_else(|| Base::CustomData.outside())?;
            match std::fs::metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(_) => Err(rt("CustomFileExists: failed to check file")),
                Ok(m) => Ok(!m.is_dir()),
            }
        })?,
    )?;
    // ImportFile(name): Imports\<name>.txt, nil when there is none.
    g.set(
        "ImportFile",
        lua.create_function(|lua, args: MultiValue| {
            let name = str_arg(lua, args.front())?.ok_or_else(|| rt("Usage: ImportFile(filename)"))?;
            check_name(&name)?;
            read_file(lua, Base::Imports, &name, true)
        })?,
    )?;
    // ExportFile(name, text): exactly two arguments; Imports\<name>.txt replaced, as `w` mode.
    g.set(
        "ExportFile",
        lua.create_function(|lua, args: MultiValue| {
            const USAGE: &str = "Usage: ExportFile(filename, text)";
            let a: Vec<Value> = args.into_iter().collect();
            if a.len() != 2 {
                return Err(rt(USAGE));
            }
            let (Some(name), Some(content)) = (str_arg(lua, a.first())?, bytes_arg(lua, a.get(1))?) else {
                return Err(rt(USAGE));
            };
            check_name(&name)?;
            write_file(Base::Imports, &name, true, b'w', &c_str(content))
        })?,
    )?;
    // ExecuteCustomLuaFile(name.lua): `FrameScript_ExecuteFile` on CustomData\<name>, as the
    // client runs a WTF file; a missing or failing file reports through the error handler, not
    // to the caller.
    g.set(
        "ExecuteCustomLuaFile",
        lua.create_function(|lua, args: MultiValue| {
            let name = str_arg(lua, args.front())?.ok_or_else(|| rt("Usage: ExecuteCustomLuaFile(filename)"))?;
            check_name(&name)?;
            let ext_ok = name.rfind('.').is_some_and(|i| name[i..].eq_ignore_ascii_case(".lua"));
            if !ext_ok {
                return Err(rt("ExecuteCustomLuaFile: filename must end with .lua"));
            }
            let path = resolve(Base::CustomData, &name, false).ok_or_else(|| Base::CustomData.outside())?;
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
    Ok(())
}

/// The login screens' set (`Glue_LoadScriptFunctionsHook`): the file functions, then
/// `EncryptPassword` and `EncryptedServerLogin`, which only the glue VM gets.
pub(crate) fn install_glue(lua: &Lua) -> mlua::Result<()> {
    install_files(lua)?;
    super::crypt::install(lua)
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    install_files(lua)?;
    let g = lua.globals();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn lua_in(dir: &std::path::Path) -> Lua {
        let _ = CUSTOM_DIR.set(dir.join("CustomData"));
        let _ = IMPORTS_DIR.set(dir.join("Imports"));
        let lua = Lua::new();
        install_glue(&lua).unwrap();
        lua
    }

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("np_files_test_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn text_mode_writes_crlf_and_reads_it_back_as_lf() {
        let d = dir();
        let lua = lua_in(&d);
        lua.load(r#"WriteCustomFile("t1", "a\nb")"#).exec().unwrap();
        let base = CUSTOM_DIR.get().unwrap().clone();
        assert_eq!(std::fs::read(base.join("t1")).unwrap(), b"a\r\nb");
        let back: String = lua.load(r#"return ReadCustomFile("t1")"#).eval().unwrap();
        assert_eq!(back, "a\nb");
        lua.load(r#"WriteCustomFile("t2", "a\nb", "b")"#).exec().unwrap();
        assert_eq!(std::fs::read(base.join("t2")).unwrap(), b"a\nb");
        lua.load(r#"ExportFile("t3", "x\ny")"#).exec().unwrap();
        let imports = IMPORTS_DIR.get().unwrap().clone();
        assert_eq!(std::fs::read(imports.join("t3.txt")).unwrap(), b"x\r\ny");
        assert!(!base.join("t1.tmp").exists());
    }

    #[test]
    fn the_password_pair_takes_the_dlls_failure_paths() {
        let lua = lua_in(&dir());
        let same: String = lua.load(r#"return EncryptPassword(":encrypted:abc")"#).eval().unwrap();
        assert_eq!(same, ":encrypted:abc");
        // SAFETY: tests in this module don't read the variable concurrently with this one.
        unsafe { std::env::remove_var("WOW_ENCRYPTION_KEY") };
        let err = lua.load(r#"EncryptPassword("test")"#).exec().unwrap_err().to_string();
        assert!(err.contains("EncryptPassword: WOW_ENCRYPTION_KEY is not set"), "{err}");
        let err = lua.load(r#"EncryptedServerLogin("u", "plain")"#).exec().unwrap_err().to_string();
        assert!(err.contains("must start with :encrypted:"), "{err}");
        let err = lua.load(r#"EncryptedServerLogin("u")"#).exec().unwrap_err().to_string();
        assert!(err.contains("Usage: EncryptedServerLogin"), "{err}");
    }
}
