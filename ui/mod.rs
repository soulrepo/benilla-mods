//! benilla-octo's Lua error log: every UI error, with its stack, appended to
//! `benilla-config/Logs/lua-errors.log`, and printed to the client's log as a warning (so it also
//! lands in `octo/out/logs/errors.log`). Repeats are counted, and written again only at 1, 10,
//! 100 and so on, so a per-frame error cannot flood the file.

use std::io::Write as _;
use std::sync::OnceLock;

use mlua::Lua;

static LOG_FILE: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Seat the file (the mod's `app/mod.rs`).
pub fn set_log_file(path: std::path::PathBuf) {
    let _ = LOG_FILE.set(path);
}

fn write(message: &str, stack: &str, count: u32) {
    let worth = count == 1 || (count >= 10 && count.to_string().trim_end_matches('0') == "1");
    if !worth {
        return;
    }
    let first = message.lines().next().unwrap_or("");
    eprintln!("lua error (x{count}): {first}");
    // `BENILLA_ERRORLOG=<file>` sends the log there when the app named none (the addon harness).
    if LOG_FILE.get().is_none() {
        if let Some(p) = std::env::var_os("BENILLA_ERRORLOG") {
            let _ = LOG_FILE.set(std::path::PathBuf::from(p));
        }
    }
    let Some(path) = LOG_FILE.get() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(f, "---- unix {now}  x{count}\n{message}\n{stack}");
}

fn install_common(lua: &Lua) -> mlua::Result<()> {
    lua.globals().set(
        "__errorlog_write",
        lua.create_function(|_, (message, stack, count): (String, Option<String>, Option<u32>)| {
            write(&message, stack.as_deref().unwrap_or(""), count.unwrap_or(1));
            Ok(())
        })?,
    )?;
    lua.load(include_str!("lua/errorlog.lua"))
        .set_name("@errorlog\\errorlog.lua")
        .exec()
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    install_common(lua)
}

/// The login screens' errors too.
pub(crate) fn install_glue(lua: &Lua) -> mlua::Result<()> {
    install_common(lua)
}

#[cfg(test)]
mod tests {
    use crate::script::UiScript;

    /// The handler an addon saves and sets again is its own, and each error reaches it once.
    #[test]
    fn a_handler_set_is_the_handler_got() {
        let s = UiScript::new().unwrap();
        s.run(
            "hits = 0 mine = function() hits = hits + 1 end \
             seterrorhandler(mine) \
             for i = 1, 5 do local old = geterrorhandler() seterrorhandler(function() end) seterrorhandler(old) end \
             same = geterrorhandler() == mine \
             local b = CreateFrame('Button') \
             b:SetScript('OnClick', function() error('boom') end) \
             b:Click()",
        )
        .unwrap();
        assert!(s.eval::<bool>("return same").unwrap());
        assert_eq!(s.eval::<i32>("return hits").unwrap(), 1);
    }
}
