//! nampower's spell queue (`spellcast.cpp` Spell_C_CastSpellHook / BeginCast, `main.cpp`
//! InSpellQueueWindow / EffectiveCastEndMs / processQueues): a press inside the last part of a
//! cast or the GCD is held and cast the moment they end; outside the window a press during a
//! cast or the GCD is dropped silently instead of failing on the server. The core's cast gate
//! asks [`gate`] ahead of each attempt and tells [`sent`] each send.
//!
//! A server-rejected cast is retried (3 times within 500 ms), one refused for a cooldown that ends
//! inside NP_CooldownQueueWindowMs is queued for its end, and the latency buffer rises 5 ms on a
//! rejection (at most every 5 s, by NP_MaxBufferIncreaseMs at most) and falls 5 ms every 10 s.
//!
//! An on-swing spell refused while one is pending is queued (NP_QueueOnSwingSpells, off by default)
//! and cast again when the pending one swings.
//!
//! A ground spell pressed inside NP_TargetingQueueWindowMs is queued the same way, its cursor up
//! meanwhile with terrain clicks ignored, and quickcast at the point under the cursor when it
//! pops (NP_QueueTargetingSpells). NP_QuickcastTargetingSpells quickcasts every ground spell as
//! it is cast, and NP_QuickcastOnDoubleCast a ground spell pressed again while its cursor is up.
//!
//! NP_ReplaceMatchingNonGcdCategory: a queued off-GCD spell gives its place to a later one of its
//! category. NP_OptimizeBufferUsingPacketTimings: the buffer is the server's measured delay.
//!
//! A channel ends here (checkForStopChanneling) once a spell is queued and its end, less
//! NP_ChannelLatencyReductionPercentage of the latency, has come; after ChannelStopCastingNextTick
//! (or a second press of the same spell within 350 ms, NP_DoubleCastToEndChannelEarly) a press is
//! always in the window and the channel ends at its next tick. NP_InterruptChannelsOutsideQueueWindow
//! lets a press outside the channel's window cast at once.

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
    if let Ok(mut h) = crate::spell::OCTO_TARGETING_REPRESS.write() {
        *h = Some(targeting_repress);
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
    pub max_buffer_increase_ms: u64,
    pub queue_on_cooldown: bool,
    pub cooldown_window_ms: u64,
    pub retry_rejected: bool,
    pub spam_protection: bool,
    pub prevent_mount_capped: bool,
    pub queue_on_swing: bool,
    pub on_swing_buffer_ms: u64,
    pub queue_targeting: bool,
    pub targeting_window_ms: u64,
    pub quickcast_targeting: bool,
    pub quickcast_on_double_cast: bool,
    pub channel_latency_pct: u64,
    pub double_cast_ends_channel: bool,
    pub interrupt_channels_outside_window: bool,
    pub replace_category: bool,
    pub packet_timings: bool,
}

pub(crate) static SETTINGS: Mutex<Settings> = Mutex::new(Settings {
    queue_cast_time: true,
    queue_instant: true,
    queue_channeling: true,
    spell_window_ms: 500,
    channel_window_ms: 1500,
    non_gcd_buffer_ms: 100,
    buffer_ms: 55,
    max_buffer_increase_ms: 30,
    queue_on_cooldown: true,
    cooldown_window_ms: 250,
    retry_rejected: true,
    spam_protection: true,
    prevent_mount_capped: true,
    queue_on_swing: false,
    on_swing_buffer_ms: 500,
    queue_targeting: true,
    targeting_window_ms: 500,
    quickcast_targeting: false,
    quickcast_on_double_cast: false,
    channel_latency_pct: 75,
    double_cast_ends_channel: false,
    interrupt_channels_outside_window: false,
    replace_category: false,
    packet_timings: false,
});

#[derive(Default)]
struct CastData {
    cast_end: u64,
    gcd_end: u64,
    delay_end: u64,
    channeling: bool,
    channel_end: u64,
    /// gCastData.channelStartMs / channelTickTimeMs / cancelChannelNextTick.
    channel_start: u64,
    channel_tick: u64,
    cancel_next_tick: bool,
    /// gLastCastData.attemptTimeMs, with `last_attempt` the double press's test.
    last_attempt_at: u64,
    last_cast_start: u64,
    last_cast_time: u32,
    normal: Option<u32>,
    non_gcd: Vec<u32>,
    casting_queued: bool,
    events: Vec<(i64, u32)>,
    cast_spell: u32,
    channel_spell: u32,
    next_cast_id: u64,
    /// gCastHistory: castId, spell, target guid, cast type, start (ms).
    history: Vec<(u64, u32, u64, i64, u64)>,
    last_guid: u64,
    /// gBufferTimeMs, raised on rejected casts and lowered every 10 s; 0 = unset (the setting).
    buffer: u64,
    last_buffer_increase: u64,
    last_buffer_decrease: u64,
    /// The cooldown queues' ends (ms), with their spell.
    cooldown_normal: Option<(u32, u64)>,
    cooldown_non_gcd: Option<(u32, u64)>,
    /// The casts whose SMSG_CAST_RESULT is still to come (castResult WAITING_FOR_SERVER), oldest
    /// first: id, spell, start (ms), cast time (ms).
    waiting: Vec<(u64, u32, u64, u64)>,
    /// gLastServerSpellDelayMs (0 = none known) and lastCastUsedServerDelay.
    server_delay: u64,
    used_server_delay: bool,
    /// Retries per cast id.
    retries: Vec<(u64, u32)>,
    /// Cast ids the server failed.
    failed: Vec<u64>,
    errors: Vec<&'static str>,
    /// The on-swing spell: pending (accepted, not yet swung), queued (refused, to cast again once
    /// the pending one swings), its spell, and when the last one swung or was refused.
    on_swing_pending: bool,
    on_swing_queued: Option<u32>,
    on_swing_spell: u32,
    on_swing_start: u64,
    on_swing_recast: Option<u32>,
    /// gCastData.targetingSpellQueued / targetingSpellId: the ground spell a queue holds, its
    /// cursor up meanwhile (`EnableSpellTargeting`).
    targeting_queued: u32,
    /// The spell of the last attempt (gLastCastData.attemptSpellId), the double cast's test.
    last_attempt: u32,
    /// A cursor to raise for a queued ground spell, taken by `process_queues`.
    raise_cursor: Option<u32>,
}

static DATA: Mutex<Option<CastData>> = Mutex::new(None);
static PLAYER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// GetLatencyMs: the world link's mean latency (GetNetStats'), 0 before a pong.
static LATENCY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The player's descriptor words (nampower's unitdata), if published.
fn player_words() -> Option<Vec<u32>> {
    let me = PLAYER.load(std::sync::atomic::Ordering::Relaxed);
    let units = benilla_ui::script::octo_mods::nampower::unitdata::UNITS.read().ok()?;
    units.as_ref()?.get(&me).cloned()
}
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

/// The attempt's CastType (as SPELL_CAST_EVENT's).
fn cast_type(spell: u32) -> i64 {
    let (attr, attr_ex, targets) = (col(spell, 6), col(spell, 7), col(spell, 13));
    let gcd = on_gcd(spell);
    if attr & 0x4 != 0 {
        2
    } else if attr_ex & (0x4 | 0x40) != 0 {
        3
    } else if targets & (0x20 | 0x40) != 0 {
        if gcd { 4 } else { 5 }
    } else if !gcd {
        1
    } else {
        0
    }
}

const ON_SWING_QUEUED: i64 = 0;
const ON_SWING_QUEUE_POPPED: i64 = 1;
const NORMAL_QUEUED: i64 = 2;
const NORMAL_QUEUE_POPPED: i64 = 3;
const NON_GCD_QUEUED: i64 = 4;
const NON_GCD_QUEUE_POPPED: i64 = 5;

fn effective_cast_end(d: &CastData, s: &Settings) -> u64 {
    if d.channeling && s.queue_channeling {
        if !s.interrupt_channels_outside_window {
            return d.channel_end;
        }
        if d.channel_end.saturating_sub(now()) < s.channel_window_ms {
            return d.channel_end;
        }
    }
    d.cast_end.max(d.delay_end)
}

fn in_window(d: &CastData, s: &Settings, remaining_cast: u64, remaining_gcd: u64, t: u64) -> bool {
    in_window_for(d, s, remaining_cast, remaining_gcd, t, false)
}

fn in_window_for(d: &CastData, s: &Settings, remaining_cast: u64, remaining_gcd: u64, t: u64, targeting: bool) -> bool {
    if d.channeling {
        if s.queue_channeling {
            if d.cancel_next_tick {
                return true;
            }
            return d.channel_end.saturating_sub(t) < s.channel_window_ms;
        }
        return false;
    }
    let window = if targeting { s.targeting_window_ms } else { s.spell_window_ms };
    let force = benilla_ui::script::octo_mods::nampower::scripts::FORCE_QUEUE.load(std::sync::atomic::Ordering::Relaxed);
    if remaining_cast > 0 {
        return remaining_cast < window || force;
    }
    if remaining_gcd > 0 {
        return remaining_gcd < window || force;
    }
    false
}

/// gNonGcdCastQueue's `push`: at most 6 queued, the oldest dropped; with
/// NP_ReplaceMatchingNonGcdCategory, a spell takes the place of the queued one that shares its
/// nonzero StartRecoveryCategory. `plain`: its cast type is NON_GCD, not TARGETING_NON_GCD.
fn push_non_gcd(d: &mut CastData, s: &Settings, spell: u32, plain: bool) {
    let category = col(spell, 157);
    if s.replace_category && plain && category != 0 {
        if let Some(q) = d.non_gcd.iter_mut().find(|q| col(**q, 157) == category) {
            *q = spell;
            return;
        }
    }
    if d.non_gcd.len() == 6 {
        d.non_gcd.remove(0);
    }
    d.non_gcd.push(spell);
}

/// GetServerDelayMs: the buffer a cast gets. With NP_OptimizeBufferUsingPacketTimings, the server's
/// own delay on the last cast when it is known and under 200 ms, but never twice running.
fn server_delay(d: &mut CastData, s: &Settings) -> u64 {
    if s.packet_timings && !d.used_server_delay && d.server_delay > 0 && d.server_delay < 200 {
        d.used_server_delay = true;
        return d.server_delay;
    }
    d.used_server_delay = false;
    d.buffer
}

/// CastResultHandlerHook (SMSG_CAST_RESULT): a success settles the oldest waiting cast of the
/// spell, and times the server on it; a failure settles the newest.
pub(crate) fn cast_result(spell: u32, success: bool) {
    let latency = LATENCY.load(std::sync::atomic::Ordering::Relaxed);
    with(|d| {
        d.server_delay = 0;
        let at = if success {
            d.waiting.iter().position(|w| w.1 == spell)
        } else {
            d.waiting.iter().rposition(|w| w.1 == spell)
        };
        let Some(at) = at else { return };
        let (_, _, start, cast_ms) = d.waiting.remove(at);
        if success && latency > 0 {
            d.server_delay = match now().saturating_sub(start).saturating_sub(latency + cast_ms) {
                0 => 1,
                delay => delay + 15,
            };
        }
    });
}

/// Spell_C_CastSpellHook's decision: true casts now, false holds (queued or dropped).
fn gate(spell: u32, item: u32, cast_ms: u32) -> bool {
    if col(spell, 0) == 0 {
        return true;
    }
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    with(|d| {
        take_stop_request(d);
        d.last_cast_time = cast_ms;
        // preventMountingWhenBuffCapped: a mount with 32 buffs up breaks the dismount.
        if s.prevent_mount_capped {
            let mounts = (0..3).any(|i| col(spell, 61 + i) == 6 && col(spell, 91 + i) == 78);
            if mounts {
                if let Some(w) = player_words() {
                    let capped = w.get(0x2F..0x2F + 32).is_some_and(|b| b.iter().all(|a| *a != 0));
                    if capped && w.get(0x85).copied().unwrap_or(0) == 0 {
                        d.errors.push("Preventing mounting due to buff cap (breaks dismount)");
                        return false;
                    }
                }
            }
        }
        // A second press of the same spell within 350 ms, 500 ms into a channel, ends it at its
        // next tick (a retried cast is no press).
        let t = now();
        let retrying = d.casting_queued
            && d.history.iter().find(|h| h.1 == spell).is_some_and(|h| d.retries.iter().any(|r| r.0 == h.0));
        if d.channeling && !d.cancel_next_tick && !retrying && s.double_cast_ends_channel && d.channel_start > 0
            && t.saturating_sub(d.channel_start) > 500
            && d.last_attempt == spell && t.saturating_sub(d.last_attempt_at) < 350
        {
            d.cancel_next_tick = true;
        }
        d.last_attempt_at = t;
        d.last_attempt = spell;
        if d.casting_queued {
            return true;
        }
        // An on-swing spell is independent of the cast bar and the GCD.
        if col(spell, 6) & 0x4 != 0 {
            return true;
        }
        let gcd = on_gcd(spell);
        if gcd && d.cooldown_normal.is_some() {
            d.cooldown_normal = None;
            d.events.push((NORMAL_QUEUE_POPPED, spell));
        } else if let Some((queued, _)) = d.cooldown_non_gcd.take() {
            d.events.push((NON_GCD_QUEUE_POPPED, queued));
        }
        let chan = channeling(spell);
        let targeting = col(spell, 13) & (0x20 | 0x40) != 0;
        let special = special(spell);
        let remaining_cast = effective_cast_end(d, &s).saturating_sub(t);
        let remaining_gcd = d.gcd_end.saturating_sub(t);
        let window = !special && in_window_for(d, &s, remaining_cast, remaining_gcd, t, targeting);
        // Items are not queued here.
        let no_queue = benilla_ui::script::octo_mods::nampower::scripts::NO_QUEUE.load(std::sync::atomic::Ordering::Relaxed);
        // A ground spell (Spell_C_CastSpellHook's targeting arm): held with its cursor up.
        if item == 0 && targeting && !no_queue && (!chan || s.queue_channeling) && s.queue_targeting && window {
            if cast_ms > 0 {
                if s.queue_cast_time {
                    d.normal = Some(spell);
                    d.targeting_queued = spell;
                    d.raise_cursor = Some(spell);
                    d.events.push((NORMAL_QUEUED, spell));
                    return false;
                }
            } else if s.queue_instant {
                if gcd {
                    d.normal = Some(spell);
                    d.targeting_queued = spell;
                    d.raise_cursor = Some(spell);
                    d.events.push((NORMAL_QUEUED, spell));
                    return false;
                } else if remaining_cast > 0 {
                    if !d.non_gcd.contains(&spell) {
                        push_non_gcd(d, &s, spell, true);
                        d.targeting_queued = spell;
                        d.raise_cursor = Some(spell);
                        d.events.push((NON_GCD_QUEUED, spell));
                    }
                    return false;
                }
            }
        }
        if item == 0 && !targeting && !no_queue && (!chan || s.queue_channeling) && window {
            let wanted = if cast_ms > 0 { s.queue_cast_time } else if chan { s.queue_channeling } else { s.queue_instant };
            if wanted {
                if gcd {
                    d.normal = Some(spell);
                    d.events.push((NORMAL_QUEUED, spell));
                    return false;
                } else if remaining_cast > 0 {
                    if !d.non_gcd.contains(&spell) {
                        push_non_gcd(d, &s, spell, true);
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
        // Spam protection: an instant (or DISABLED_WHILE_ACTIVE) spell sent within 500 ms, still
        // unanswered or a success at the same target, is not sent again.
        if s.spam_protection && (cast_ms == 0 || col(spell, 6) & 0x0200_0000 != 0) {
            if let Some(&(id, _, guid, _, start)) = d.history.iter().find(|h| h.1 == spell) {
                if !d.failed.contains(&id) && t.saturating_sub(start) < 500 && guid == d.last_guid {
                    return false;
                }
            }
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
        if d.buffer == 0 {
            d.buffer = s.buffer_ms;
        }
        let mut buffer = server_delay(d, &s);
        d.server_delay = 0;
        // Lower the buffer back towards the minimum, every 10 s.
        if t.saturating_sub(d.last_buffer_decrease) > 10_000 {
            if d.buffer > s.buffer_ms {
                d.buffer -= 5;
            }
            d.last_buffer_decrease = t;
        }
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
        // A new cast drops a cooldown queue for its own kind (Spell_C_CastSpellHook's head).
        d.cast_end = if cast > 0 { t + cast + buffer } else { 0 };
        d.cast_spell = if cast > 0 { spell } else { 0 };
        d.last_cast_start = t;
        d.next_cast_id += 1;
        let entry = (d.next_cast_id, spell, d.last_guid, cast_type(spell), t);
        d.history.insert(0, entry);
        d.history.truncate(20);
        d.waiting.push((d.next_cast_id, spell, t, cast));
        // gCastHistory holds 30.
        let oldest = d.next_cast_id.saturating_sub(30);
        d.waiting.retain(|w| w.0 > oldest);
    });
}

/// ResetCastFlags (a failed own cast) and the channel packets' timing.
pub(crate) fn reset_cast() {
    with(|d| {
        d.cast_end = 0;
        d.cast_spell = 0;
        d.gcd_end = 0;
        reset_channel(d);
    });
}
/// Spell_C_SpellFailedHook's tail: the cooldown queue on NOT_READY, the retries and the buffer
/// on NOT_READY / ITEM_NOT_READY / SPELL_IN_PROGRESS. `cooldown_ms` is the spell's own cooldown
/// still to run.
pub(crate) fn on_failure(spell: u32, reason: u8, cooldown_ms: u32) {
    const NOT_READY: u8 = 60;
    const ITEM_NOT_READY: u8 = 40;
    const IN_PROGRESS: u8 = 97;
    if !matches!(reason, NOT_READY | ITEM_NOT_READY | IN_PROGRESS) {
        return;
    }
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    with(|d| {
        let t = now();
        let hist = d.history.iter().find(|h| h.1 == spell).copied();
        if let Some(h) = hist {
            d.failed.push(h.0);
            if d.failed.len() > 20 {
                d.failed.remove(0);
            }
        }
        if reason == NOT_READY && cooldown_ms > 0 {
            if s.queue_on_cooldown && u64::from(cooldown_ms) < s.cooldown_window_ms {
                if let Some((_, _, _, kind, _)) = hist {
                    let end = t + u64::from(cooldown_ms);
                    if kind == 1 || kind == 5 {
                        // The DLL holds it in the non-GCD queue, where it replaces its category's.
                        if s.replace_category && kind == 1 && col(spell, 157) != 0 {
                            d.non_gcd.retain(|q| col(*q, 157) != col(spell, 157));
                        }
                        d.cooldown_non_gcd = Some((spell, end));
                        d.events.push((NON_GCD_QUEUED, spell));
                    } else {
                        d.cooldown_normal = Some((spell, end));
                        d.events.push((NORMAL_QUEUED, spell));
                    }
                }
            }
            return;
        }
        if reason == ITEM_NOT_READY || !s.retry_rejected {
            return;
        }
        let Some((id, _, _, kind, start)) = hist else { return };
        if start + 500 > t {
            let tries = d.retries.iter().find(|r| r.0 == id).map_or(0, |r| r.1);
            if tries < 3 {
                d.retries.retain(|r| r.0 != id);
                d.retries.push((id, tries + 1));
                d.retries.truncate(20);
                if kind == 1 || kind == 5 {
                    d.delay_end = t + d.buffer.max(s.buffer_ms);
                    if !d.non_gcd.contains(&spell) {
                        push_non_gcd(d, &s, spell, kind == 1);
                    }
                    d.events.push((NON_GCD_QUEUED, spell));
                } else if d.gcd_end <= t {
                    d.normal = Some(spell);
                    d.events.push((NORMAL_QUEUED, spell));
                }
            }
        }
        if t.saturating_sub(d.last_buffer_increase) > 5_000 {
            let cur = d.buffer.max(s.buffer_ms);
            if cur - s.buffer_ms < s.max_buffer_increase_ms {
                d.buffer = cur + 5;
                d.last_buffer_increase = t;
            }
        }
    });
}

/// ClearQueuedSpells (SpellStopCasting): every queue popped.
pub(crate) fn clear_queued() {
    with(|d| {
        if let Some(spell) = d.normal.take().or(d.cooldown_normal.take().map(|c| c.0)) {
            d.events.push((NORMAL_QUEUE_POPPED, spell));
        }
        d.cooldown_normal = None;
        for spell in std::mem::take(&mut d.non_gcd) {
            d.events.push((NON_GCD_QUEUE_POPPED, spell));
        }
        if let Some((spell, _)) = d.cooldown_non_gcd.take() {
            d.events.push((NON_GCD_QUEUE_POPPED, spell));
        }
        d.targeting_queued = 0;
    });
}

/// An on-swing spell's attempt returned (Spell_C_CastSpellHook's on-swing arm): accepted, it is
/// pending until it swings; refused with NP_QueueOnSwingSpells on, it is queued once the buffer
/// since the last swing has passed.
pub(crate) fn on_swing_attempt(spell: u32, ok: bool) {
    if col(spell, 6) & 0x4 == 0 {
        return;
    }
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    with(|d| {
        let t = now();
        if ok {
            d.on_swing_pending = true;
            d.on_swing_spell = spell;
            return;
        }
        let no_queue = benilla_ui::script::octo_mods::nampower::scripts::NO_QUEUE.load(std::sync::atomic::Ordering::Relaxed);
        if s.queue_on_swing && !no_queue && !d.casting_queued {
            if t.saturating_sub(d.on_swing_start) > s.on_swing_buffer_ms {
                d.events.push((ON_SWING_QUEUED, spell));
                d.on_swing_queued = Some(spell);
            }
        } else {
            d.on_swing_start = t;
        }
    });
}

/// Our spell go (SpellGoHook): an on-swing spell swung; the queued one is cast again.
pub(crate) fn own_spell_go(spell: u32) {
    if col(spell, 6) & 0x4 == 0 {
        return;
    }
    with(|d| {
        if d.channeling {
            return;
        }
        d.on_swing_start = now();
        d.on_swing_pending = false;
        if let Some(queued) = d.on_swing_queued.take() {
            d.events.push((ON_SWING_QUEUE_POPPED, queued));
            d.on_swing_recast = Some(queued);
        }
    });
}

/// ResetOnSwingFlags, on a failure of the pending on-swing spell.
pub(crate) fn on_swing_failed(spell: u32) {
    with(|d| {
        if spell == d.on_swing_spell {
            d.on_swing_pending = false;
            d.on_swing_queued = None;
            d.on_swing_spell = 0;
        }
    });
}

/// The attempt's target guid (TryCast's, else the selection), for the cast history.
pub(crate) fn note_attempt(guid: u64) {
    with(|d| d.last_guid = guid);
}
/// checkForStopChanneling: with a spell queued, the channel ends here once its end less the
/// latency reduction has come, or, after ChannelStopCastingNextTick, at its next tick (less the
/// latency reduction, or the buffer when there is none).
fn check_for_stop_channeling(d: &mut CastData, s: &Settings) {
    if !s.queue_channeling || (d.normal.is_none() && d.non_gcd.is_empty()) {
        return;
    }
    let t = now();
    let mut remaining = d.channel_end.saturating_sub(t);
    let latency = LATENCY.load(std::sync::atomic::Ordering::Relaxed);
    let mut reduction = 0;
    if latency > 0 && s.channel_latency_pct != 0 {
        reduction = latency * s.channel_latency_pct / 100;
        remaining = remaining.saturating_sub(reduction);
    }
    if remaining == 0 {
        reset_channel(d);
    } else if d.cancel_next_tick && d.channel_start > 0 && t.saturating_sub(d.channel_start) < 60_000 {
        let buffer = if d.buffer == 0 { s.buffer_ms } else { d.buffer };
        // The next tick, but not the one just past until the buffer has gone by.
        let mut next = d.channel_start;
        while next < t.saturating_sub(buffer) {
            next += d.channel_tick.max(1);
        }
        let mut tick = next.saturating_sub(t);
        if tick > 0 {
            tick = if latency > 0 && s.channel_latency_pct != 0 {
                tick.saturating_sub(reduction)
            } else {
                tick.saturating_sub(buffer)
            };
        }
        if tick == 0 {
            reset_channel(d);
        }
    }
}

/// Script_ChannelStopCastingNextTick (`STOP_CHANNEL_NEXT_TICK`, taken by the next attempt or
/// frame): while channeling, the next press is queued and ends the channel at its next tick.
fn take_stop_request(d: &mut CastData) {
    use benilla_ui::script::octo_mods::nampower::scripts::STOP_CHANNEL_NEXT_TICK;
    if STOP_CHANNEL_NEXT_TICK.swap(false, std::sync::atomic::Ordering::Relaxed) && d.channeling {
        d.cancel_next_tick = true;
    }
}

/// ResetChannelingFlags.
fn reset_channel(d: &mut CastData) {
    d.cancel_next_tick = false;
    d.channeling = false;
    d.channel_start = 0;
    d.channel_end = 0;
    d.channel_spell = 0;
    d.channel_tick = 0;
}

/// SpellChannelStartHandlerHook: a channel of ours, its tick time from the first effect with an
/// amplitude inside the duration, scaled as the duration is (haste). A far-sight channel (mind
/// control and its kin) is not one.
pub(crate) fn channel_start(spell: u32, duration_ms: u32) {
    with(|d| {
        let farsight = col(spell, 7) & 0x2000 != 0 || matches!(spell, 19832 | 23014 | 13180);
        if duration_ms == 0 || farsight || col(spell, 0) == 0 {
            reset_channel(d);
            return;
        }
        let t = now();
        let duration = u64::from(duration_ms);
        d.channeling = true;
        d.channel_start = t;
        d.channel_end = t + duration;
        d.channel_spell = spell;
        let mut original = benilla_ui::script::octo_mods::nampower::spell::duration_ms(spell);
        // Arcane Missiles: its +1 s aura is a duration modifier.
        if matches!(spell, 5143 | 5144 | 5145 | 8416 | 8417 | 10211 | 10212 | 25345)
            && benilla_ui::script::octo_mods::nampower::data::apply_mod(spell, 1, 0.0) > 0.0
        {
            original += 1000;
        }
        let reduction = if original > 0 && original < 1_000_000 { duration as f32 / original as f32 } else { 1.0 };
        let mut amplitude = u64::from(col(spell, 94));
        if amplitude == 0 || amplitude > duration {
            amplitude = u64::from(col(spell, 95));
        }
        if amplitude == 0 || amplitude > duration {
            amplitude = u64::from(col(spell, 96));
        }
        d.channel_tick = (amplitude as f32 * reduction) as u64;
        if d.channel_tick == 0 || d.channel_tick > duration {
            d.channel_tick = duration;
        }
    });
}
pub(crate) fn channel_update(remaining_ms: u32) {
    with(|d| {
        if remaining_ms == 0 {
            reset_channel(d);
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
fn process_queues(
    mut cast: crate::spell::ScriptCast,
    clock: Option<Res<crate::ui_script::UiClock>>,
    me: Res<crate::net::SelfGuid>,
    occlusion: Option<Res<crate::target::PickOcclusion>>,
    ping: Option<Res<crate::net::PingShared>>,
    mut last_ground: Local<Option<u32>>,
) {
    if let Some(ping) = ping {
        let ms = ping.0.lock().map_or(None, |c| c.avg_latency_ms()).unwrap_or(0);
        LATENCY.store(u64::from(ms), std::sync::atomic::Ordering::Relaxed);
    }
    if let (Some(o), Ok(mut p)) = (occlusion.as_deref(), crate::spell::OCTO_GROUND_POINT.lock()) {
        *p = o.point.map(benilla_assets::coords::bevy_to_wow);
    }
    PLAYER.store(me.0.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    use benilla_ui::script::octo_mods::nampower::scripts::{CastNow, CAST_NOW, QUEUE_IN_WINDOW, QUEUE_READY};
    use std::sync::atomic::Ordering::Relaxed;
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    // ISceneEndHook: is it time to end the channel?
    with(|d| {
        take_stop_request(d);
        if d.channeling {
            check_for_stop_channeling(d, &s);
        }
    });
    // GetCastInfo / GetCurrentCastingInfo's state, every time on the GetTime clock (seconds).
    if let Some(clock) = clock {
        with(|d| {
            let t = now();
            let to_s = |ms: u64| clock.ui_now + (ms as f64 - t as f64) / 1000.0;
            let (active, end) = if d.channeling && d.channel_spell != 0 {
                (d.channel_spell, d.channel_end)
            } else if d.cast_spell != 0 {
                (d.cast_spell, d.cast_end.max(d.gcd_end))
            } else {
                (0, 0)
            };
            let entry = d.history.iter().find(|h| h.1 == active).copied();
            let snapshot = CastNow {
                casting: d.cast_end > t,
                channeling: d.channeling,
                active: entry.filter(|_| active != 0).map(|(id, spell, guid, kind, start)| {
                    (id, spell, guid, kind, to_s(start), to_s(end), end.saturating_sub(t), end.saturating_sub(start))
                }),
                gcd_end_s: if d.gcd_end > 0 { to_s(d.gcd_end) } else { 0.0 },
                gcd_remaining_ms: d.gcd_end.saturating_sub(t),
            };
            if let Ok(mut c) = CAST_NOW.lock() {
                *c = snapshot;
            }
        });
    }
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
        if let Some(spell) = d.on_swing_recast.take() {
            return Some(spell);
        }
        if let Some((spell, end)) = d.cooldown_non_gcd {
            if end <= t {
                d.cooldown_non_gcd = None;
                d.events.push((NON_GCD_QUEUE_POPPED, spell));
                return Some(spell);
            }
        }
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
        if let Some((spell, end)) = d.cooldown_normal {
            if end <= t {
                d.cooldown_normal = None;
                d.events.push((NORMAL_QUEUE_POPPED, spell));
                return Some(spell);
            }
        }
        None
    });
    // EnableSpellTargeting: a queued ground spell's cursor, up while it waits.
    if let Some(spell) = with(|d| d.raise_cursor.take()) {
        let word = (col(spell, 13) & 0xffff) as u16;
        cast.ladder.ground.enter_as(spell, crate::spell::CastCommit::Spell, word, false);
    }
    let waiting = with(|d| d.targeting_queued);
    crate::spell::OCTO_TERRAIN_CLICK_BLOCKED.store(waiting != 0, Relaxed);
    if let Some(spell) = next {
        let targeting = with(|d| {
            d.casting_queued = true;
            std::mem::take(&mut d.targeting_queued)
        });
        crate::spell::OCTO_TERRAIN_CLICK_BLOCKED.store(false, Relaxed);
        if targeting != 0 && cast.ladder.ground.spell() == Some(targeting) {
            // The queue's own cursor goes; the cast raises the spell's.
            cast.ladder.stop_targeting();
        }
        crate::ui_spellbook::cast_spell(&mut cast, spell, false);
        // Spell_C_TargetSpellHook: a queued ground spell quickcasts as it waits for its point.
        if s.queue_targeting && quickcasts(spell) && cast.ladder.ground.spell() == Some(spell) {
            cast.ladder.octo_quickcast();
        }
        with(|d| d.casting_queued = false);
    }
    // NP_QuickcastTargetingSpells: every ground spell quickcasts as its cursor comes up.
    let ground = cast.ladder.ground.spell();
    if ground != *last_ground {
        *last_ground = ground;
        if let Some(spell) = ground {
            if s.quickcast_targeting && waiting == 0 && quickcasts(spell) {
                cast.ladder.octo_quickcast();
            }
        }
    }
}

/// Spell_C_TargetSpellHook's test: a spell whose only target is a destination, that summons no
/// guardian.
fn quickcasts(spell: u32) -> bool {
    col(spell, 13) == 0x40 && col(spell, 61) != 41
}

fn fire_queue_events(mut vm: crate::script_calls::VmWith<()>) {
    let (events, errors) = with(|d| (std::mem::take(&mut d.events), std::mem::take(&mut d.errors)));
    if events.is_empty() && errors.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for e in errors {
            script.fire_event("UI_ERROR_MESSAGE", vec![V::Str(e.to_string())]);
        }
        for (code, spell) in events {
            script.fire_event("SPELL_QUEUE_EVENT", vec![V::Int(code), V::Int(i64::from(spell))]);
        }
    });
}

/// The double cast (`CGSpellBook_CastSpellHook`, `CGActionBar_UseActionHook`): with a ground
/// spell's cursor up, a press while casting or channeling is blocked (1), and a press of the spell
/// last attempted quickcasts it (2) unless it summons a guardian; else the press goes on (0).
fn targeting_repress(spell: u32) -> u8 {
    const SUMMON_GUARDIAN: u32 = 41;
    let s = *SETTINGS.lock().unwrap_or_else(|p| p.into_inner());
    if !s.quickcast_on_double_cast || spell == 0 {
        return 0;
    }
    with(|d| {
        let t = now();
        if d.channeling || effective_cast_end(d, &s) >= t && effective_cast_end(d, &s) > 0 {
            return 1;
        }
        if d.last_attempt == spell && col(spell, 61) != SUMMON_GUARDIAN {
            return 2;
        }
        0
    })
}
