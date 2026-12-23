//! `src/group/Membership.cpp`'s one bit: whether the last roster signal found the player in a
//! group. It is the DLL's, so a `/reload` keeps it and a logout clears it (`app/group.rs`).

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use mlua::Lua;

pub static IN_GROUP: AtomicBool = AtomicBool::new(false);

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    // __classicapi_in_group(now) -> what it was: store the bit (ui/lua/group.lua).
    lua.globals().set(
        "__classicapi_in_group",
        lua.create_function(|_, now: bool| Ok(IN_GROUP.swap(now, Relaxed)))?,
    )
}
