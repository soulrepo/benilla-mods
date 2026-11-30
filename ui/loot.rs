//! `C_Loot`'s corpse walk, UI half: `LootAllCorpses`, `ScanNearbyLoot`, `IsScanInProgress`,
//! `GetLastScanResults`. The walk itself (open each lootable corpse in range in turn, take or
//! only read its loot, release it) is the app half's (`app/loot.rs`); the two meet here.

use std::sync::{Mutex, RwLock};

use mlua::{Lua, Value};

/// One corpse as the walk found it.
#[derive(Clone, Debug, Default)]
pub struct ScannedCorpse {
    pub guid: u64,
    pub coin: u32,
    /// `(itemID, count)`.
    pub items: Vec<(u32, u32)>,
}

/// A walk the UI asked for and the app has not started: `(take, maxCorpses)`.
static REQUEST: Mutex<Option<(bool, u32)>> = Mutex::new(None);
/// The walk in progress (or asked for), and the corpses read so far / in the last walk.
static STATE: RwLock<(bool, Vec<ScannedCorpse>)> = RwLock::new((false, Vec::new()));

/// The app takes a request (once).
pub fn take_request() -> Option<(bool, u32)> {
    REQUEST.lock().ok()?.take()
}

/// The app's progress: a corpse read, or the walk's end.
pub fn push_result(corpse: ScannedCorpse) {
    if let Ok(mut s) = STATE.write() {
        s.1.push(corpse);
    }
}
pub fn finish() {
    if let Ok(mut s) = STATE.write() {
        s.0 = false;
    }
}

fn start(take: bool, max: Option<f64>) -> bool {
    let Ok(mut s) = STATE.write() else { return false };
    if s.0 {
        return false;
    }
    *s = (true, Vec::new());
    if let Ok(mut r) = REQUEST.lock() {
        *r = Some((take, max.map_or(0, |m| m.max(0.0) as u32)));
    }
    true
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let ns: mlua::Table = match lua.globals().get::<Value>("C_Loot")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    // LootAllCorpses([maxCorpses]) / ScanNearbyLoot([maxCorpses]): true when a walk starts; its
    // end fires LOOT_SCAN_COMPLETED, even when no corpse was in range.
    ns.set("LootAllCorpses", lua.create_function(|_, max: Option<f64>| Ok(start(true, max)))?)?;
    ns.set("ScanNearbyLoot", lua.create_function(|_, max: Option<f64>| Ok(start(false, max)))?)?;
    ns.set(
        "IsScanInProgress",
        lua.create_function(|_, ()| Ok(STATE.read().map(|s| s.0).unwrap_or(false)))?,
    )?;
    ns.set(
        "GetLastScanResults",
        lua.create_function(|lua, ()| {
            let out = lua.create_table()?;
            let corpses = STATE.read().map(|s| s.1.clone()).unwrap_or_default();
            for (i, c) in corpses.iter().enumerate() {
                let t = lua.create_table()?;
                t.set("guid", format!("0x{:016X}", c.guid))?;
                t.set("coin", c.coin)?;
                let items = lua.create_table()?;
                for (j, (id, count)) in c.items.iter().enumerate() {
                    let it = lua.create_table()?;
                    it.set("itemID", *id)?;
                    it.set("count", *count)?;
                    items.raw_set(j + 1, it)?;
                }
                t.set("items", items)?;
                out.raw_set(i + 1, t)?;
            }
            Ok(out)
        })?,
    )?;
    lua.globals().set("C_Loot", ns)?;
    Ok(())
}
