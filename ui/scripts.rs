//! The Rust half of nampower's scripts (`lua/scripts.lua`, SCRIPTS.md): the player's movement
//! flags, aura cancels and expiries, and the spell rows' durations, icons, ranges and targets.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

use mlua::{Lua, MultiValue, Value};

/// The player's movement flags, from the app half each frame.
pub static MOVE_FLAGS: AtomicU32 = AtomicU32::new(0);
/// Spell ids whose aura on the player to cancel (`CMSG_CANCEL_AURA`), drained by the app half.
pub static CANCELS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The spell queue's flags and state (`app/queue.rs`): a QueueSpellByName forces the window, a
/// *NoQueue cast skips the queue; the app writes whether a press is in the window and whether
/// nothing is in the way (QueueScript).
pub static FORCE_QUEUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// ChannelStopCastingNextTick's request, made while channeling, for the queue to take.
pub static STOP_CHANNEL_NEXT_TICK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static NO_QUEUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static QUEUE_IN_WINDOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static QUEUE_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// SpellStopCasting ran: the app clears the queues and the cast state.
pub static CLEAR_QUEUED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The cast state GetCastInfo and GetCurrentCastingInfo read (`app/queue.rs`): whether a cast and
/// a channel run, the active cast's history entry (castId, spell, guid, castType, start s, end s,
/// remaining ms, duration ms), the GCD's end (s) and its remaining ms.
#[derive(Clone, Copy, Debug, Default)]
pub struct CastNow {
    pub casting: bool,
    pub channeling: bool,
    pub active: Option<(u64, u32, u64, i64, f64, f64, u64, u64)>,
    pub gcd_end_s: f64,
    pub gcd_remaining_ms: u64,
}
pub static CAST_NOW: std::sync::Mutex<CastNow> = std::sync::Mutex::new(CastNow {
    casting: false,
    channeling: false,
    active: None,
    gcd_end_s: 0.0,
    gcd_remaining_ms: 0,
});

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "__nampower_queue_flags",
        lua.create_function(|_, (force, no_queue): (bool, bool)| {
            FORCE_QUEUE.store(force, std::sync::atomic::Ordering::Relaxed);
            NO_QUEUE.store(no_queue, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        })?,
    )?;
    g.set(
        "ChannelStopCastingNextTick",
        lua.create_function(|_, ()| {
            if CAST_NOW.lock().is_ok_and(|c| c.channeling) {
                STOP_CHANNEL_NEXT_TICK.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(())
        })?,
    )?;
    // __nampower_cast_now() -> casting, channeling, castInfo table | nil
    g.set(
        "__nampower_cast_now",
        lua.create_function(|lua, ()| {
            let c = CAST_NOW.lock().map(|c| *c).unwrap_or_default();
            let info = match c.active {
                Some((id, spell, guid, kind, start, end, remaining, duration)) => {
                    let t = lua.create_table()?;
                    t.set("castId", id)?;
                    t.set("spellId", spell)?;
                    t.set("guid", format!("0x{guid:016X}"))?;
                    t.set("castType", kind)?;
                    t.set("castStartS", start)?;
                    t.set("castEndS", end)?;
                    t.set("castRemainingMs", remaining)?;
                    t.set("castDurationMs", duration)?;
                    t.set("gcdEndS", c.gcd_end_s)?;
                    t.set("gcdRemainingMs", c.gcd_remaining_ms)?;
                    mlua::Value::Table(t)
                }
                None => mlua::Value::Nil,
            };
            Ok((c.casting, c.channeling, info))
        })?,
    )?;
    g.set(
        "__nampower_clear_queued",
        lua.create_function(|_, ()| {
            CLEAR_QUEUED.store(true, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        })?,
    )?;
    g.set(
        "__nampower_queue_state",
        lua.create_function(|_, ()| {
            use std::sync::atomic::Ordering::Relaxed;
            Ok((QUEUE_IN_WINDOW.load(Relaxed), QUEUE_READY.load(Relaxed)))
        })?,
    )?;
    g.set("__nampower_move_flags", lua.create_function(|_, ()| Ok(MOVE_FLAGS.load(Relaxed)))?)?;
    g.set(
        "__nampower_cancel_aura",
        lua.create_function(|_, id: u32| {
            if let Ok(mut c) = CANCELS.lock() {
                c.push(id);
            }
            Ok(())
        })?,
    )?;
    // __nampower_aura_expiry(slot) -> the GetTime() instant the player's aura in that raw slot
    // runs out, 0 for none.
    g.set(
        "__nampower_aura_expiry",
        lua.create_function(|lua, slot: u8| {
            let a = crate::script::aura::AuraState { slot, ..Default::default() };
            Ok(crate::script::aura::expiry_of(lua, &a))
        })?,
    )?;
    // __nampower_spell(id) -> durationMs, iconPath, iconId, minRange, maxRange, attributes,
    // attributesEx, aura1..3, target1..3; nothing for an unknown id.
    g.set(
        "__nampower_spell",
        lua.create_function(|lua, id: i64| {
            let Some(r) = super::spell::rec(id as u32) else { return Ok(MultiValue::new()) };
            let mut v = vec![
                Value::Integer(i64::from(r.duration_ms)),
                match &r.icon {
                    Some(p) => Value::String(lua.create_string(p)?),
                    None => Value::Nil,
                },
                Value::Integer(i64::from(r.icon_id)),
                Value::Number(f64::from(r.range.0)),
                Value::Number(f64::from(r.range.1)),
                Value::Integer(i64::from(r.attributes)),
                Value::Integer(i64::from(r.attributes_ex)),
            ];
            v.extend(r.effect_apply_aura.iter().map(|a| Value::Integer(i64::from(*a))));
            v.extend(r.effect_implicit_target_a.iter().map(|a| Value::Integer(i64::from(*a))));
            Ok(MultiValue::from_vec(v))
        })?,
    )?;
    // __nampower_local_mark(index, guid): a raid mark set here alone (index 0 clears the guid's).
    g.set(
        "__nampower_local_mark",
        lua.create_function(|_, (index, guid): (usize, Option<String>)| {
            let guid = guid
                .and_then(|g| u64::from_str_radix(g.trim_start_matches("0x"), 16).ok())
                .unwrap_or(0);
            let Ok(mut marks) = crate::script::unit::RAID_MARKS.write() else { return Ok(false) };
            for m in marks.iter_mut() {
                if guid != 0 && *m == guid {
                    *m = 0;
                }
            }
            if (1..=8).contains(&index) {
                marks[index - 1] = guid;
            }
            Ok(true)
        })?,
    )?;
    g.set(
        "__nampower_icon_path",
        lua.create_function(|_, id: u32| Ok(super::spell::icon_path(id).map(str::to_owned)))?,
    )?;
    Ok(())
}
