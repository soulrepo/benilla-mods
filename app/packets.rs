//! `tweakPacketBudget`: how many milliseconds of a frame the server's packets may take. What is
//! left over runs in the next frames, in wire order, ahead of what arrived since.
//!
//! Deviation: 1.12.1's poll runs every packet that has arrived before the frame goes on
//! (`0x5384d0`, `0x53860e`), however long that takes. A held packet is handled as if it had
//! arrived that much later: packets stay in order, and none is dropped. An update packet that only
//! changes units' values runs as if the server had sent a packet for every [`BLOCKS`] of them
//! ([`cut`]); any other runs whole.
//!
//! A wait ends within [`MAX_WAIT`]: each frame runs at least the share of the queue that spreads it
//! evenly over what is left of that ([`owed`]). Never held: a packet that answers the player's own
//! cast or moves the player ([`Hurry::Through`]), one that changes session or world and all behind
//! it ([`Hurry::All`]), and any packet while the in-game interface is down.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use benilla_protocol::SessionEvent;
use benilla_world::span_trace;
use bevy::prelude::*;

/// The longest a packet waits, whatever the budget. Bounds the queue too.
const MAX_WAIT: Duration = Duration::from_millis(100);

/// The most units' values blocks an update packet keeps together.
const BLOCKS: usize = 4;

/// The queue of packets a frame left over, and the setting.
#[derive(Resource, Default)]
pub(crate) struct Packets {
    /// Zero without limit.
    budget: Duration,
    /// What earlier frames left, in wire order.
    held: Vec<SessionEvent>,
    /// When each run of [`Self::held`] arrived, and how many events it still has.
    arrived: VecDeque<(Instant, usize)>,
    /// The last arrivals stopped inside a packet, whose other events come next.
    inside: bool,
    /// The last frame that ran packets.
    last: Option<Instant>,
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<Packets>().add_systems(Update, read_setting);
}

/// `WOW_PACKET_BUDGET=<ms>` stands in for the CVar for a run.
fn read_setting(
    cvars: Option<Res<crate::cvars::Cvars>>,
    mut packets: ResMut<Packets>,
    mut env: Local<Option<Option<String>>>,
) {
    let Some(cvars) = cvars.filter(|c| c.is_changed()) else {
        return;
    };
    let env = env.get_or_insert_with(|| std::env::var("WOW_PACKET_BUDGET").ok());
    packets.budget = budget(env.as_deref().or(cvars.get("tweakPacketBudget")).unwrap_or("0"));
}

/// The setting's text in milliseconds, up to a second; anything else is no limit.
fn budget(text: &str) -> Duration {
    let ms = text.trim().parse::<f64>().unwrap_or(0.0);
    if ms.is_finite() && ms > 0.0 {
        Duration::from_secs_f64(ms.min(1000.0) / 1000.0)
    } else {
        Duration::ZERO
    }
}

/// Whether a frame left packets over.
pub(crate) fn waiting(world: &World) -> bool {
    world.get_resource::<Packets>().is_some_and(|p| !p.held.is_empty())
}

/// The frame's packets through the handlers: every one that waits or arrived, or those the budget
/// lets through.
pub(crate) fn dispatch(world: &mut World, new: Vec<SessionEvent>) {
    dispatch_at(world, new, Instant::now());
}

fn dispatch_at(world: &mut World, new: Vec<SessionEvent>, now: Instant) {
    let me = world.get_resource::<crate::net::SelfGuid>().and_then(|g| g.0);
    let ui_up = crate::ui_script::ingame_ui_up_in(world);
    let Some(mut packets) = world.get_resource_mut::<Packets>() else {
        crate::net::handlers::dispatch(world, new);
        return;
    };
    let budget = packets.budget;
    if budget.is_zero() && packets.held.is_empty() {
        crate::net::handlers::dispatch(world, new);
        return;
    }
    let new = if budget.is_zero() || !ui_up {
        new
    } else {
        let inside = packets.inside;
        if let Some(last) = new.last() {
            packets.inside = !crate::net::handlers::ends_its_packet(last);
        }
        cut(new, inside)
    };
    let mut events = std::mem::take(&mut packets.held);
    let mut arrived = std::mem::take(&mut packets.arrived);
    // How many run whatever the budget.
    let frame = packets.last.replace(now).map_or(Duration::ZERO, |l| now.saturating_duration_since(l));
    let mut must = if budget.is_zero() || !ui_up { usize::MAX } else { owed(&arrived, now, frame) };
    for (i, ev) in new.iter().enumerate() {
        match hurry(ev, me) {
            Hurry::No => {}
            Hurry::Through => must = must.max(events.len() + i + 1),
            Hurry::All => must = usize::MAX,
        }
    }
    if !new.is_empty() {
        arrived.push_back((now, new.len()));
        events.extend(new);
    }
    let total = events.len();
    let began = Instant::now();
    let left = crate::net::handlers::dispatch_until(world, events, |ran| {
        ran >= must && began.elapsed() >= budget
    });
    let mut ran = total - left.len();
    while let Some((_, n)) = arrived.front_mut() {
        let took = ran.min(*n);
        *n -= took;
        ran -= took;
        if *n > 0 {
            break;
        }
        arrived.pop_front();
    }
    if span_trace::on() {
        let oldest = arrived.front().map_or(0.0, |(at, _)| at.elapsed().as_secs_f64() * 1000.0);
        span_trace::count("packets held", left.len() as f64);
        span_trace::count("packets held ms", oldest);
    }
    if let Some(mut packets) = world.get_resource_mut::<Packets>() {
        packets.held = left;
        packets.arrived = arrived;
    }
}

/// How many events run this frame whatever the budget, for the queue `arrived` left by earlier
/// frames: of all that arrived up to some moment, the part a frame as long as the last one is of
/// the wait that moment's arrivals have left.
fn owed(arrived: &VecDeque<(Instant, usize)>, now: Instant, frame: Duration) -> usize {
    let mut count = 0;
    let mut owed = 0;
    for (at, n) in arrived {
        count += n;
        let left = MAX_WAIT.saturating_sub(now.saturating_duration_since(*at));
        owed = owed.max(if left <= frame {
            count
        } else {
            (count as f64 * frame.as_secs_f64() / left.as_secs_f64()).ceil() as usize
        });
    }
    owed
}

/// `events` with an [`SessionEvent::ObjectUpdateEnd`] after every [`BLOCKS`] blocks of an update
/// packet whose blocks are all the values of units and players: each such block stands alone, and
/// the server sends one in a packet of its own as well. A create, a release, a move or an item's
/// block can belong with another block, so its packet stays whole. 1.12.1 writes every block of a
/// packet before it notifies any (`0x4651a0`). `inside`: `events` begins inside a packet, which
/// stays whole.
fn cut(events: Vec<SessionEvent>, inside: bool) -> Vec<SessionEvent> {
    let mut out = Vec::with_capacity(events.len() + events.len() / BLOCKS);
    // Where the update packet begins in `out`, and whether every block so far is a unit's values.
    let mut open = inside.then_some((0, false));
    for ev in events {
        match &ev {
            SessionEvent::ObjectUpdateEnd => {
                if let Some((from, true)) = open.take() {
                    let blocks = out.split_off(from);
                    let last = blocks.len();
                    for (i, block) in blocks.into_iter().enumerate() {
                        out.push(block);
                        if (i + 1) % BLOCKS == 0 && i + 1 < last {
                            out.push(SessionEvent::ObjectUpdateEnd);
                        }
                    }
                }
            }
            _ if crate::net::handlers::ends_its_packet(&ev) => open = None,
            SessionEvent::ObjectValues { guid, .. } => {
                let unit = benilla_protocol::guid::is_player(*guid)
                    || benilla_protocol::guid::is_creature_or_pet(*guid);
                let (from, units) = open.unwrap_or((out.len(), true));
                open = Some((from, units && unit));
            }
            _ => open = Some((open.map_or(out.len(), |(from, _)| from), false)),
        }
        out.push(ev);
    }
    out
}

/// What a packet's arrival lets through whatever the budget.
#[derive(Debug, PartialEq)]
enum Hurry {
    No,
    /// It, and what is ahead of it.
    Through,
    /// Every packet that waits, those behind it too.
    All,
}

fn hurry(ev: &SessionEvent, me: Option<u64>) -> Hurry {
    let mine = |guid: &u64| me == Some(*guid);
    match ev {
        SessionEvent::Connected { .. }
        | SessionEvent::CharacterLoginFailed { .. }
        | SessionEvent::LoggedOut
        | SessionEvent::Disconnected { .. }
        | SessionEvent::TransferPending { .. }
        | SessionEvent::TransferAborted { .. }
        | SessionEvent::Worldport { .. } => Hurry::All,
        SessionEvent::CastResult { .. }
        | SessionEvent::ChannelStart { .. }
        | SessionEvent::ChannelUpdate { .. }
        | SessionEvent::CancelAutoRepeat
        | SessionEvent::ClientControl { .. } => Hurry::Through,
        SessionEvent::SpellStart { caster, .. }
        | SessionEvent::SpellGo { caster, .. }
        | SessionEvent::SpellDelayed { caster, .. }
        | SessionEvent::SpellFailedOther { caster, .. }
            if mine(caster) =>
        {
            Hurry::Through
        }
        SessionEvent::Teleport { guid, .. }
        | SessionEvent::ForceSpeedChange { guid, .. }
        | SessionEvent::KnockBack { guid, .. }
            if mine(guid) =>
        {
            Hurry::Through
        }
        _ => Hurry::No,
    }
}

#[cfg(test)]
mod tests;
