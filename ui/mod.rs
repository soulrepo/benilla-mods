//! ClassicAPI (<https://github.com/brues-code/ClassicAPI>): the later clients' API brought back to
//! 1.12. Built from what the installed addons actually call (`octo/octo survey`), not the whole
//! DLL. grom's benilla-octo `script/compat/classic_api/` is the reference.

use mlua::Lua;

/// The Lua half, run in this order once per in-game VM, after the stock surface.
const CHUNKS: &[(&str, &str)] = &[("timer.lua", include_str!("lua/timer.lua"))];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    for (name, src) in CHUNKS {
        lua.load(*src).set_name(format!("@ClassicAPI\\{name}")).exec()?;
    }
    Ok(())
}
