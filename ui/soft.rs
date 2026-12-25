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
/// The object of an interact request of kind 3.
pub static INTERACT_GUID: AtomicU64 = AtomicU64::new(0);
pub static INTERACT_REQUEST: AtomicU8 = AtomicU8::new(0);

/// One soft target's icon: its side (1 enemy, 2 friend, 3 interact), where it stands on screen
/// (0..1 from the bottom left) and the cursor image over it (`Attack`, `UnableSpeak`, ...).
#[derive(Clone, Debug)]
pub struct SoftIcon {
    pub side: u8,
    pub x: f32,
    pub y: f32,
    pub stem: String,
}

pub static SOFT_ICONS: std::sync::Mutex<Vec<SoftIcon>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_soft_icons() -> { { side, x, y, stem }, ... } or nil when empty
    g.set(
        "__classicapi_soft_icons",
        lua.create_function(|lua, ()| {
            let Ok(icons) = SOFT_ICONS.lock() else {
                return Ok(None);
            };
            if icons.is_empty() {
                return Ok(None);
            }
            let out = lua.create_table()?;
            for (i, icon) in icons.iter().enumerate() {
                let t = lua.create_table()?;
                t.set("side", icon.side)?;
                t.set("x", icon.x)?;
                t.set("y", icon.y)?;
                t.set("stem", icon.stem.as_str())?;
                out.raw_set(i + 1, t)?;
            }
            Ok(Some(out))
        })?,
    )?;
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
    // __classicapi_interact_guid(guid): the right click on that object, false for no guid.
    g.set(
        "__classicapi_interact_guid",
        lua.create_function(|_, guid: Option<String>| {
            let guid = guid.and_then(|g| u64::from_str_radix(g.get(2..)?, 16).ok()).unwrap_or(0);
            if guid != 0 {
                INTERACT_GUID.store(guid, Relaxed);
                INTERACT_REQUEST.store(3, Relaxed);
            }
            Ok(guid != 0)
        })?,
    )?;
    Ok(())
}
