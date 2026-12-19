//! The player and unit state ClassicAPI's globals read that only the app holds: movement flags,
//! shapeshift form, outdoors, unit speeds, the left/right modifier keys; and the clipboard
//! `CopyToClipboard` writes. The app half (`app/player.rs`) publishes and drains them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;

use mlua::{Lua, MultiValue, Value};

pub static MOVE_FLAGS: AtomicU32 = AtomicU32::new(0);
pub static OUTDOORS: AtomicBool = AtomicBool::new(true);
pub static STEALTHED: AtomicBool = AtomicBool::new(false);
pub static MOUNTED: AtomicBool = AtomicBool::new(false);
/// Bit 1 left shift, 2 right shift, 4 left ctrl, 8 right ctrl, 16 left alt, 32 right alt.
pub static KEYS: AtomicU8 = AtomicU8::new(0);
/// Bit 1 left, 2 right, 4 middle, 8 button 4, 16 button 5.
pub static MOUSE: AtomicU8 = AtomicU8::new(0);
/// guid -> (current, run, swim), yards a second.
pub static SPEEDS: Mutex<Option<HashMap<u64, [f32; 3]>>> = Mutex::new(None);
pub static CLIPBOARD: Mutex<Option<String>> = Mutex::new(None);
/// The player's equipped item guids: index 0 is inventory slot 1 (head).
pub static EQUIPPED: Mutex<[u64; 19]> = Mutex::new([0; 19]);
/// One `Faction.dbc` row.
#[derive(Clone, Debug, Default)]
pub struct FactionRecord {
    pub name: String,
    pub description: String,
    /// The parent (`team`), 0 for none.
    pub parent: u32,
    /// `reputationIndex`, -1 for none.
    pub rep_index: i32,
}

/// `Faction.dbc` by id.
static FACTIONS: std::sync::OnceLock<HashMap<u32, FactionRecord>> = std::sync::OnceLock::new();

pub fn set_factions(map: HashMap<u32, FactionRecord>) {
    let _ = FACTIONS.set(map);
}

/// A `Faction.dbc` row, `None` before the table is read or for no such id.
pub fn faction_record(id: u32) -> Option<FactionRecord> {
    FACTIONS.get()?.get(&id).cloned()
}

/// Frames left for `CastAtCursor` to place its reticle at the cursor; 0 for no request.
pub static CAST_AT_CURSOR: AtomicU8 = AtomicU8::new(0);

/// A `.queststatuses` request owed to the server (`app/quests.rs`).
pub static QUEST_QUERY: AtomicBool = AtomicBool::new(false);

/// Each totem slot's creature (fire, earth, water, air), 0 for none.
pub static TOTEM_GUIDS: Mutex<[u64; 4]> = Mutex::new([0; 4]);
/// `PLAYER_CRIT_PERCENTAGE` and the ranged one after it.
pub static CRIT: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_can_use_item(itemID) -> bool: C_PlayerInfo.CanUseItem, the tooltip's "red
    // requirement line" gate (level, class, race, proficiency, skill, spell, rank, reputation),
    // the predicate the merchant's isUsable comes from. An uncached item reads usable.
    g.set(
        "__classicapi_can_use_item",
        lua.create_function(|lua, id: u32| {
            if id == 0 {
                return Ok(false);
            }
            let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
            Ok(crate::script::item_stats::item_usable_by_id(lua, &model, id))
        })?,
    )?;
    // __classicapi_player_state() -> moveFlags, form, outdoors, stealthed, mounted. The form is
    // `UNIT_FIELD_BYTES_1` byte 2 read at the call, as unit/ShapeshiftForm.cpp's ReadCurrentForm
    // reads the descriptor: UPDATE_SHAPESHIFT_FORM's check runs inside UPDATE_BONUS_ACTIONBAR, before
    // a per-frame copy would have caught up with the new byte.
    g.set(
        "__classicapi_player_state",
        lua.create_function(|lua, ()| {
            Ok((
                MOVE_FLAGS.load(Relaxed),
                crate::script::stat_read::read_self(lua, |own| own.shapeshift_form()),
                OUTDOORS.load(Relaxed),
                STEALTHED.load(Relaxed),
                MOUNTED.load(Relaxed),
            ))
        })?,
    )?;
    g.set("__classicapi_keys", lua.create_function(|_, ()| Ok(KEYS.load(Relaxed)))?)?;
    g.set(
        "__classicapi_crit",
        lua.create_function(|_, ()| Ok(CRIT.lock().map(|c| *c).unwrap_or((0.0, 0.0))))?,
    )?;
    g.set(
        "__classicapi_totem_guid",
        lua.create_function(|_, slot: usize| {
            let g = TOTEM_GUIDS.lock().ok().and_then(|t| t.get(slot.wrapping_sub(1)).copied()).unwrap_or(0);
            Ok((g != 0).then(|| format!("0x{g:016X}")))
        })?,
    )?;
    // __classicapi_faction(id) -> name, description; nothing for an id not in Faction.dbc.
    g.set(
        "__classicapi_faction",
        lua.create_function(|_, id: u32| {
            Ok(faction_record(id).map_or((None, None), |f| (Some(f.name), Some(f.description))))
        })?,
    )?;
    g.set(
        "__classicapi_cast_at_cursor",
        lua.create_function(|_, ()| {
            CAST_AT_CURSOR.store(5, Relaxed);
            Ok(())
        })?,
    )?;
    g.set(
        "__classicapi_quest_query",
        lua.create_function(|_, ()| {
            QUEST_QUERY.store(true, Relaxed);
            Ok(())
        })?,
    )?;
    g.set("__classicapi_mouse", lua.create_function(|_, ()| Ok(MOUSE.load(Relaxed)))?)?;
    // __classicapi_unit_speed(token) -> current, run, swim (nothing for an unknown unit)
    g.set(
        "__classicapi_unit_speed",
        lua.create_function(|lua, token: String| {
            let guid = {
                let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &token).ok().flatten()
            };
            let Some(guid) = guid else { return Ok(MultiValue::new()) };
            let s = SPEEDS.lock().ok().and_then(|m| m.as_ref()?.get(&guid).copied());
            Ok(match s {
                Some([c, r, w]) => MultiValue::from_vec(vec![
                    Value::Number(f64::from(c)),
                    Value::Number(f64::from(r)),
                    Value::Number(f64::from(w)),
                ]),
                None => MultiValue::new(),
            })
        })?,
    )?;
    // __classicapi_item_guid(bag, slot) -> "0x…" or nil; bag nil is an equipped slot (1-19).
    g.set(
        "__classicapi_item_guid",
        lua.create_function(|lua, (bag, slot): (Option<i64>, u32)| {
            let guid = match bag {
                None => EQUIPPED
                    .lock()
                    .ok()
                    .and_then(|e| e.get((slot as usize).wrapping_sub(1)).copied())
                    .unwrap_or(0),
                Some(bag) => {
                    let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
                    crate::script::held::held_slot(lua, &model, bag, slot).map_or(0, |s| s.guid)
                }
            };
            Ok((guid != 0).then(|| format!("0x{guid:016X}")))
        })?,
    )?;
    g.set(
        "__classicapi_clipboard",
        lua.create_function(|_, text: String| {
            if let Ok(mut c) = CLIPBOARD.lock() {
                *c = Some(text);
            }
            Ok(())
        })?,
    )?;
    Ok(())
}
