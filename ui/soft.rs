//! The Interact Key's UI half: the soft-interact object the app picks each frame, and the
//! requests `C_PlayerInteractionManager.InteractUnit` and the INTERACTTARGET / INTERACTMOUSEOVER
//! bindings leave for the app to carry out (`app/soft.rs`).

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

use mlua::Lua;

/// The soft-interact object's guid, 0 for none.
pub static SOFT_INTERACT: AtomicU64 = AtomicU64::new(0);
/// The soft enemy's and soft friend's guids (action targeting), 0 for none.
pub static SOFT_ENEMY: AtomicU64 = AtomicU64::new(0);
pub static SOFT_FRIEND: AtomicU64 = AtomicU64::new(0);
/// A pending interact: 0 none, 1 the soft-interact object (or the target), 2 the mouseover.
pub static INTERACT_REQUEST: AtomicU8 = AtomicU8::new(0);

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_soft_interact() -> "0x…" or nil
    g.set(
        "__classicapi_soft_interact",
        lua.create_function(|_, ()| {
            let guid = SOFT_INTERACT.load(Relaxed);
            Ok((guid != 0).then(|| format!("0x{guid:016X}")))
        })?,
    )?;
    // __classicapi_soft_unit("enemy" | "friend") -> "0x…" or nil
    g.set(
        "__classicapi_soft_unit",
        lua.create_function(|_, side: String| {
            let guid = if side == "enemy" { SOFT_ENEMY.load(Relaxed) } else { SOFT_FRIEND.load(Relaxed) };
            Ok((guid != 0).then(|| format!("0x{guid:016X}")))
        })?,
    )?;
    // __classicapi_interact(kind): 1 soft / any interact, 2 mouseover.
    g.set(
        "__classicapi_interact",
        lua.create_function(|_, kind: u8| {
            INTERACT_REQUEST.store(kind, Relaxed);
            Ok(())
        })?,
    )?;
    Ok(())
}
