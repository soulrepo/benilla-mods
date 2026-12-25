//! nampower's own-cast events (EVENTS.md, `spellcast.cpp`, `spellevents.cpp`, `spellchannel.cpp`):
//! SPELL_CAST_EVENT off each cast attempt's return (the core's TryCast hook), SPELL_FAILED_SELF off
//! the failure reporter, and SPELL_CHANNEL_START / SPELL_CHANNEL_UPDATE off the channel packets.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

use bevy::prelude::*;
use benilla_protocol::SessionEvent as E;
use benilla_ui::script::ScriptValue as V;

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::ChannelStart, channel_events)
        .net_handler(K::ChannelUpdate, channel_events)
        .net_handler(K::CastResult, |In(ev): In<E>| {
            if let E::CastResult { spell_id, success, .. } = ev {
                super::queue::cast_result(spell_id, success);
            }
        })
        .add_systems(Update, fire_queued);
    if let Ok(mut h) = crate::spell::OCTO_CAST_ATTEMPT.write() {
        *h = Some(|spell, ok, guid, item| {
            super::queue::note_attempt(guid);
            super::queue::on_swing_attempt(spell, ok);
            push(Queued::Cast { spell, ok, guid, item })
        });
    }
    if let Ok(mut h) = crate::spell::report::OCTO_CAST_FAILED.write() {
        *h = Some(|spell, reason, server| push(Queued::Failed { spell, reason, server }));
    }
}

enum Queued {
    Cast { spell: u32, ok: bool, guid: u64, item: u32 },
    Failed { spell: u32, reason: u8, server: bool },
}

static QUEUE: Mutex<Vec<Queued>> = Mutex::new(Vec::new());
/// gCastData.channelSpellId: the channel the last start began (0 for none or a far-sight one).
static CHANNEL_SPELL: AtomicU32 = AtomicU32::new(0);

fn push(q: Queued) {
    if let Ok(mut v) = QUEUE.lock() {
        v.push(q);
    }
}

fn g(guid: u64) -> V {
    V::Str(format!("0x{guid:016X}"))
}

fn col(spell: u32, c: usize) -> u32 {
    benilla_ui::script::octo_mods::nampower::spell::raw_cols(spell, c, 1).first().copied().unwrap_or(0)
}

/// The attempt's CastType (`spellcast.cpp`): ON_SWING 2, CHANNEL 3, TARGETING 4 / TARGETING_NON_GCD
/// 5, NON_GCD 1, else NORMAL 0.
fn cast_type(spell: u32) -> i64 {
    let (attr, attr_ex, targets, start_cat) = (col(spell, 6), col(spell, 7), col(spell, 13), col(spell, 157));
    let on_gcd = spell != 51714 && start_cat == 133;
    if attr & 0x4 != 0 {
        2
    } else if attr_ex & (0x4 | 0x40) != 0 {
        3
    } else if targets & (0x20 | 0x40) != 0 {
        if on_gcd { 4 } else { 5 }
    } else if !on_gcd {
        1
    } else {
        0
    }
}

fn player_guid_field(me: u64, at: usize) -> u64 {
    let units = benilla_ui::script::octo_mods::nampower::unitdata::UNITS.read();
    units
        .ok()
        .and_then(|u| {
            let w = u.as_ref()?.get(&me)?;
            Some(u64::from(*w.get(at)?) | (u64::from(*w.get(at + 1)?) << 32))
        })
        .unwrap_or(0)
}

fn fire_queued(mut vm: crate::script_calls::VmWith<()>, clock: Option<Res<crate::ui_script::UiClock>>) {
    use benilla_ui::script::octo_mods::nampower::scripts::CLEAR_QUEUED;
    if CLEAR_QUEUED.swap(false, Relaxed) {
        // SpellStopCasting: ClearQueuedSpells, ResetCastFlags.
        super::queue::clear_queued();
        super::queue::reset_cast();
    }
    let now_ms = clock.map_or(0, |c| (c.ui_now * 1000.0).max(0.0) as u64);
    let queued: Vec<Queued> = match QUEUE.lock() {
        Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
        _ => return,
    };
    vm.run(|script| {
        let Some(script) = script else { return };
        for q in queued {
            match q {
                Queued::Cast { spell, ok, guid, item } => script.fire_event(
                    "SPELL_CAST_EVENT",
                    vec![V::Int(i64::from(ok)), V::Int(i64::from(spell)), V::Int(cast_type(spell)), g(guid), V::Int(i64::from(item))],
                ),
                Queued::Failed { spell, reason, server } => {
                    // DONT_REPORT, Auto Shot, and Arcane Surge's CANT_DO_THAT_YET are not reported.
                    if reason == 23 || spell == 75 || (reason == 18 && (51933..=51936).contains(&spell)) {
                        continue;
                    }
                    super::queue::reset_cast();
                    super::queue::on_swing_failed(spell);
                    let cd = benilla_ui::script::octo_mods::nampower::cooldown::remaining_ms(spell, now_ms);
                    super::queue::on_failure(spell, reason, cd);
                    script.fire_event(
                        "SPELL_FAILED_SELF",
                        vec![V::Int(i64::from(spell)), V::Int(i64::from(reason)), V::Int(i64::from(server))],
                    );
                }
            }
        }
    });
}

fn channel_events(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let me = me.0.unwrap_or(0);
    let (name, args) = match ev {
        E::ChannelStart { spell_id, duration_ms } => {
            let farsight = col(spell_id, 7) & 0x2000 != 0 || matches!(spell_id, 19832 | 23014 | 13180);
            let channeling = duration_ms > 0 && col(spell_id, 0) != 0 && !farsight;
            CHANNEL_SPELL.store(if channeling { spell_id } else { 0 }, Relaxed);
            super::queue::channel_start(spell_id, if channeling { duration_ms } else { 0 });
            (
                "SPELL_CHANNEL_START",
                vec![V::Int(i64::from(spell_id)), g(player_guid_field(me, 0x10)), V::Int(i64::from(duration_ms))],
            )
        }
        E::ChannelUpdate { remaining_ms } => {
            let spell = CHANNEL_SPELL.load(Relaxed);
            super::queue::channel_update(remaining_ms);
            if remaining_ms == 0 {
                CHANNEL_SPELL.store(0, Relaxed);
            }
            (
                "SPELL_CHANNEL_UPDATE",
                vec![V::Int(i64::from(spell)), g(player_guid_field(me, 0x14)), V::Int(i64::from(remaining_ms))],
            )
        }
        _ => return,
    };
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event(name, args);
        }
    });
}
