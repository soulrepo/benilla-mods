//! nampower's spell queue (`spellcast.cpp` Spell_C_CastSpellHook / BeginCast, `main.cpp`
//! InSpellQueueWindow / EffectiveCastEndMs / processQueues): a press inside the last part of a
//! cast or the GCD is held and cast the moment they end; outside the window a press during a
//! cast or the GCD is dropped silently instead of failing on the server. The core's cast gate
//! asks [`gate`] ahead of each attempt and tells [`sent`] each send.
//!
//! Not ported: the targeting-spell queue (a ground spell is cast as the client casts it), the
//! on-swing queue (NP_QueueOnSwingSpells, off by default), the cooldown queue, the spam
//! protection and the dynamic buffer tuning (the buffer stays NP_MinBufferTimeMs).

use std::sync::Mutex;
use std::time::Instant;

use bevy::prelude::*;
use benilla_ui::script::ScriptValue as V;

pub(crate) fn build(app: &mut App) {
    if let Ok(mut h) = crate::spell::OCTO_CAST_GATE.write() {
        *h = Some(gate);
    }
    if let Ok(mut h) = crate::spell::OCTO_CAST_SENT.write() {
        *h = Some(sent);
    }
    app.add_systems(Update, (process_queues, fire_queue_events));
}

/// The settings (NP_* CVars, mirrored by `mirror_cvars`).
#[derive(Clone, Copy)]
pub(crate) struct Settings {
    pub queue_cast_time: bool,
    pub queue_instant: bool,
    pub queue_channeling: bool,
    pub spell_window_ms: u64,
    pub channel_window_ms: u64,
    pub non_gcd_buffer_ms: u64,
    pub buffer_ms: u64,
}

pub(crate) static SETTINGS: Mutex<Settings> = Mutex::new(Settings {
    queue_cast_time: true,
    queue_instant: true,
    queue_channeling: true,
    spell_window_ms: 500,
    channel_window_ms: 1500,
    non_gcd_buffer_ms: 100,
    buffer_ms: 55,
});

#[derive(Default)]
struct CastData {
    cast_end: u64,
    gcd_end: u64,
    delay_end: u64,
    channeling: bool,
    channel_end: u64,
    last_cast_start: u64,
    last_cast_time: u32,
    normal: Option<u32>,
    non_gcd: Vec<u32>,
    casting_queued: bool,
    events: Vec<(i64, u32)>,
}

static DATA: Mutex<Option<CastData>> = Mutex::new(None);
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn now() -> u64 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn with<T>(f: impl FnOnce(&mut CastData) -> T) -> T {
    let mut g = DATA.lock().unwrap_or_else(|p| p.into_inner());
    f(g.get_or_insert_with(Default::default))
}

fn col(spell: u32, c: usize) -> u32 {
    benilla_ui::script::octo_mods::nampower::spell::raw_cols(spell, c, 1).first().copied().unwrap_or(0)
}

fn on_gcd(spell: u32) -> bool {
    spell != 51714 && col(spell, 157) == 133
}

fn channeling(spell: u32) -> bool {
    col(spell, 7) & (0x4 | 0x40) != 0
}

fn special(spell: u32) -> bool {
    let effect = col(spell, 61);
    spell == 75 || col(spell, 6) & 0x20 != 0 || matches!(effect, 78 | 47 | 50 | 53 | 54 | 24 | 33 | 59)
}

const NORMAL_QUEUED: i64 = 2;
const NORMAL_QUEUE_POPPED: i64 = 3;
const NON_GCD_QUEUED: i64 = 4;
const NON_GCD_QUEUE_POPPED: i64 = 5;

fn effective_cast_end(d: &CastData, s: &Settings) -> u64 {
    if d.channeling && s.queue_channeling {
        return d.channel_end;
    }
    d.cast_end.max(d.delay_end)
}

fn in_window(d: &CastData, s: &Settings, remaining_cast: u64, remaining_gcd: u64, t: u64) -> bool {
    if d.channeling {
        if s.queue_channeling {
            return d.channel_end.saturating_sub(t) < s.channel_window_ms;
        }
        return false;
    }
    let window = s.spell_window_ms;
    let force = benilla_ui::script::octo_mods::nampower::scripts::FORCE_QUEUE.load(std::sync::atomic::Ordering::Relaxed);
    if remaining_cast > 0 {
        return remaining_cast < window || force;
    }
    if remaining_gcd > 0 {
        return remaining_gcd < window || force;
    }
    false
}

/// Spell_C_CastSpellHook's decision: true casts now, false holds (queued or dropped).
fn gate(spell: u32, item: u32, cast_ms: u32) -> bool {
    if col(spell, 0) == 0 {
        return true;
    }
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    with(|d| {
        d.last_cast_time = cast_ms;
        if d.casting_queued {
            return true;
        }
        // An on-swing spell is independent of the cast bar and the GCD.
        if col(spell, 6) & 0x4 != 0 {
            return true;
        }
        let t = now();
        let gcd = on_gcd(spell);
        let chan = channeling(spell);
        let targeting = col(spell, 13) & (0x20 | 0x40) != 0;
        let special = special(spell);
        let remaining_cast = effective_cast_end(d, &s).saturating_sub(t);
        let remaining_gcd = d.gcd_end.saturating_sub(t);
        let window = !special && in_window(d, &s, remaining_cast, remaining_gcd, t);
        // Items and ground spells are not queued here (see the header).
        let no_queue = benilla_ui::script::octo_mods::nampower::scripts::NO_QUEUE.load(std::sync::atomic::Ordering::Relaxed);
        if item == 0 && !targeting && !no_queue && (!chan || s.queue_channeling) && window {
            let wanted = if cast_ms > 0 { s.queue_cast_time } else if chan { s.queue_channeling } else { s.queue_instant };
            if wanted {
                if gcd {
                    d.normal = Some(spell);
                    d.events.push((NORMAL_QUEUED, spell));
                    return false;
                } else if remaining_cast > 0 {
                    if !d.non_gcd.contains(&spell) {
                        d.non_gcd.push(spell);
                        d.events.push((NON_GCD_QUEUED, spell));
                    }
                    return false;
                }
            }
        }
        if !special {
            if remaining_cast > 0 {
                return false;
            }
            d.cast_end = 0;
            if gcd && remaining_gcd > 0 {
                return false;
            }
            d.gcd_end = 0;
        }
        true
    })
}

/// BeginCast, at the send: the cast's end, the GCD's end and the non-GCD delay, each with the
/// latency buffer.
fn sent(spell: u32) {
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    with(|d| {
        let t = now();
        let cast = u64::from(d.last_cast_time);
        let mut buffer = s.buffer_ms;
        if channeling(spell) {
            d.channeling = true;
            let dur = benilla_ui::script::octo_mods::nampower::spell::duration_ms(spell).max(0) as u64;
            d.channel_end = t + dur;
        }
        if on_gcd(spell) {
            let gcd = u64::from(col(spell, 158)).min(1500);
            if cast + 50 < gcd {
                buffer = 0;
            } else if cast < gcd {
                buffer = buffer.saturating_sub(gcd - cast);
            }
            d.gcd_end = t + gcd + buffer;
        } else {
            d.delay_end = t + s.non_gcd_buffer_ms;
        }
        d.cast_end = if cast > 0 { t + cast + buffer } else { 0 };
        d.last_cast_start = t;
    });
}

/// ResetCastFlags (a failed own cast) and the channel packets' timing.
pub(crate) fn reset_cast() {
    with(|d| {
        d.cast_end = 0;
        d.gcd_end = 0;
        d.channeling = false;
    });
}
pub(crate) fn channel_start(duration_ms: u32) {
    with(|d| {
        if duration_ms > 0 {
            d.channeling = true;
            d.channel_end = now() + u64::from(duration_ms);
        } else {
            d.channeling = false;
        }
    });
}
pub(crate) fn channel_update(remaining_ms: u32) {
    with(|d| {
        if remaining_ms == 0 {
            d.channeling = false;
        } else {
            d.channel_end = now() + u64::from(remaining_ms);
        }
    });
}
pub(crate) fn delayed(delay_ms: u32) {
    with(|d| {
        if d.cast_end > 0 {
            d.cast_end += u64::from(delay_ms);
        }
    });
}
/// processQueues: a non-GCD spell once the cast ends, the normal one once the cast and the GCD
/// end (dropped if the last cast is more than 10 s old).
fn process_queues(mut cast: crate::spell::ScriptCast) {
    use benilla_ui::script::octo_mods::nampower::scripts::{QUEUE_IN_WINDOW, QUEUE_READY};
    use std::sync::atomic::Ordering::Relaxed;
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    // QueueScript's two tests, for the Lua half: in the window now, nothing in the way.
    with(|d| {
        let t = now();
        let remaining_cast = effective_cast_end(d, &s).saturating_sub(t);
        let remaining_gcd = d.gcd_end.saturating_sub(t);
        QUEUE_IN_WINDOW.store(in_window(d, &s, remaining_cast, remaining_gcd, t), Relaxed);
        QUEUE_READY.store(!d.channeling && effective_cast_end(d, &s).max(d.gcd_end) <= t, Relaxed);
    });
    let next = with(|d| {
        if d.channeling {
            return None;
        }
        let t = now();
        if !d.non_gcd.is_empty() && effective_cast_end(d, &s) <= t {
            let spell = d.non_gcd.remove(0);
            d.events.push((NON_GCD_QUEUE_POPPED, spell));
            return Some(spell);
        }
        if let Some(spell) = d.normal {
            if effective_cast_end(d, &s).max(d.gcd_end) <= t {
                d.normal = None;
                d.events.push((NORMAL_QUEUE_POPPED, spell));
                if t.saturating_sub(d.last_cast_start) < 10_000 {
                    return Some(spell);
                }
            }
        }
        None
    });
    if let Some(spell) = next {
        with(|d| d.casting_queued = true);
        crate::ui_spellbook::cast_spell(&mut cast, spell, false);
        with(|d| d.casting_queued = false);
    }
}

fn fire_queue_events(mut vm: crate::script_calls::VmWith<()>) {
    let events = with(|d| std::mem::take(&mut d.events));
    if events.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for (code, spell) in events {
            script.fire_event("SPELL_QUEUE_EVENT", vec![V::Int(code), V::Int(i64::from(spell))]);
        }
    });
}
