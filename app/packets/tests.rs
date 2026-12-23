use benilla_protocol::{ObjectFields, SessionEnd, SessionEventKind};

use super::*;
use crate::client_state::ClientState;
use crate::net::handlers::NetHandlerApp;

const ME: u64 = 7;

/// What ran, in order: each test packet carries a number.
#[derive(Resource, Default)]
struct Ran(Vec<u32>);

fn packet(n: u32) -> SessionEvent {
    SessionEvent::ServerUnixTime { unix_time: n }
}

fn cast(caster: u64, n: u32) -> SessionEvent {
    SessionEvent::SpellFailedOther { caster, spell_id: n }
}

fn block(n: u32) -> SessionEvent {
    SessionEvent::ObjectValues { guid: u64::from(n), fields: ObjectFields::default() }
}

fn note(In(ev): In<SessionEvent>, mut ran: ResMut<Ran>) {
    ran.0.push(match ev {
        SessionEvent::ServerUnixTime { unix_time } => unix_time,
        SessionEvent::SpellFailedOther { spell_id, .. } => spell_id,
        SessionEvent::ObjectValues { guid, .. } => guid as u32,
        SessionEvent::ObjectUpdateEnd => 1000,
        SessionEvent::Disconnected { .. } => 2000,
        _ => unreachable!(),
    });
}

/// A client in the world, where any one packet uses up `budget_ns`.
fn app(budget_ns: u64) -> App {
    let mut app = App::new();
    app.init_resource::<Ran>()
        .insert_resource(crate::net::SelfGuid(Some(ME)))
        .insert_resource(State::new(ClientState::InWorld))
        .insert_resource(Packets { budget: Duration::from_nanos(budget_ns), ..default() });
    for kind in [
        SessionEventKind::ServerUnixTime,
        SessionEventKind::SpellFailedOther,
        SessionEventKind::ObjectValues,
        SessionEventKind::ObjectUpdateEnd,
        SessionEventKind::Disconnected,
    ] {
        app.net_handler(kind, note);
    }
    app
}

fn frame(app: &mut App, new: Vec<SessionEvent>, now: Instant) -> Vec<u32> {
    dispatch_at(app.world_mut(), new, now);
    std::mem::take(&mut app.world_mut().resource_mut::<Ran>().0)
}

fn counts(app: &App) -> (usize, usize) {
    let p = app.world().resource::<Packets>();
    (p.held.len(), p.arrived.iter().map(|(_, n)| n).sum())
}

#[test]
fn off_runs_every_packet_that_arrived() {
    let mut app = app(0);
    assert_eq!(frame(&mut app, (1..=50).map(packet).collect(), Instant::now()), (1..=50).collect::<Vec<_>>());
    assert!(!waiting(app.world()));
}

#[test]
fn a_spent_budget_leaves_the_rest_ahead_of_what_arrives_next() {
    let mut app = app(1);
    let now = Instant::now();
    assert_eq!(frame(&mut app, vec![packet(1), packet(2), packet(3)], now), [1]);
    assert!(waiting(app.world()));
    assert_eq!(frame(&mut app, vec![packet(4)], now), [2]);
    assert_eq!(counts(&app), (2, 2));
    assert_eq!(frame(&mut app, vec![], now), [3]);
    assert_eq!(frame(&mut app, vec![], now), [4]);
    assert!(!waiting(app.world()));
    assert_eq!(counts(&app), (0, 0));
}

#[test]
fn a_budget_that_lasts_holds_nothing() {
    let mut app = app(60_000_000_000);
    assert_eq!(frame(&mut app, (1..=50).map(packet).collect(), Instant::now()).len(), 50);
    assert!(!waiting(app.world()));
}

#[test]
fn a_packets_events_run_in_one_frame() {
    let mut app = app(1);
    let now = Instant::now();
    let new = vec![block(1), block(2), SessionEvent::ObjectUpdateEnd, packet(3)];
    assert_eq!(frame(&mut app, new, now), [1, 2, 1000]);
    assert_eq!(frame(&mut app, vec![], now), [3]);
}

/// The packets `events` makes, each its unit guids or -1 for another block.
fn packets_of(events: Vec<SessionEvent>) -> Vec<Vec<i64>> {
    let mut out = vec![vec![]];
    for ev in events {
        match ev {
            SessionEvent::ObjectUpdateEnd => out.push(vec![]),
            SessionEvent::ObjectValues { guid, .. } => out.last_mut().unwrap().push(guid as i64),
            _ => out.last_mut().unwrap().push(-1),
        }
    }
    assert!(out.pop().unwrap().is_empty(), "the last block ends its packet");
    out
}

#[test]
fn an_update_packet_of_unit_values_is_cut_in_order() {
    let end = || SessionEvent::ObjectUpdateEnd;
    let units = |r: std::ops::RangeInclusive<u32>| r.map(block).chain([end()]).collect::<Vec<_>>();
    assert_eq!(packets_of(cut(units(1..=4), false)), [vec![1, 2, 3, 4]]);
    let mut two = units(1..=9);
    two.extend(units(10..=11));
    assert_eq!(
        packets_of(cut(two, false)),
        [vec![1, 2, 3, 4], vec![5, 6, 7, 8], vec![9], vec![10, 11]]
    );
    assert_eq!(packets_of(cut(units(1..=9), true)).len(), 1, "the tail of a packet");
    for other in [
        SessionEvent::ObjectsRemoved(vec![3]),
        SessionEvent::ObjectValues { guid: 0x4000_0000_0000_0001, fields: ObjectFields::default() },
    ] {
        for at in [0, 3, 9] {
            let mut whole = units(1..=9);
            whole.insert(at, other.clone());
            assert_eq!(packets_of(cut(whole, false)).len(), 1, "{other:?} at {at}");
        }
    }
}

#[test]
fn a_cut_packets_pieces_wait_in_order() {
    let mut app = app(1);
    let now = Instant::now();
    let new: Vec<_> = (1..=6).map(block).chain([SessionEvent::ObjectUpdateEnd, packet(7)]).collect();
    assert_eq!(frame(&mut app, new, now), [1, 2, 3, 4, 1000]);
    assert_eq!(counts(&app), (4, 4));
    assert_eq!(frame(&mut app, vec![], now), [5, 6, 1000]);
    assert_eq!(frame(&mut app, vec![], now), [7]);
}

/// A burst no budget fits is spread evenly over the bound, not run at once when it is reached.
#[test]
fn a_packet_waits_no_longer_than_the_bound() {
    let mut app = app(1);
    let start = Instant::now();
    let at = |f: u32| start + Duration::from_millis(10) * f;
    assert_eq!(frame(&mut app, (0..100).map(packet).collect(), at(0)), [0]);
    let mut ran = 1;
    for f in 1..=9 {
        let now = frame(&mut app, vec![packet(100 + f)], at(f)).len();
        assert!((9..=14).contains(&now), "frame {f} ran {now}");
        ran += now;
    }
    assert!(ran >= 100, "the burst is through in 0.1 s: {ran}");
}

#[test]
fn a_long_frame_runs_all_that_waited_through_it() {
    let mut app = app(1);
    let now = Instant::now();
    assert_eq!(frame(&mut app, vec![packet(1), packet(2), packet(3)], now), [1]);
    assert_eq!(frame(&mut app, vec![packet(4), packet(5)], now + MAX_WAIT * 2), [2, 3]);
}

/// Every frame a burst larger than a frame may take: the queue holds the bound's arrivals only.
#[test]
fn the_queue_stays_bounded_under_a_steady_overload() {
    let mut app = app(1);
    let start = Instant::now();
    let mut ran = Vec::new();
    for f in 0..200 {
        let new = (0..10).map(|i| packet(f * 10 + i)).collect();
        ran.extend(frame(&mut app, new, start + Duration::from_millis(10) * f));
        assert!(counts(&app).0 <= 10 * 11, "frame {f}");
        assert_eq!(counts(&app).0, counts(&app).1);
    }
    ran.extend(frame(&mut app, vec![], start + Duration::from_secs(60)));
    assert_eq!(ran, (0..2000).collect::<Vec<_>>(), "each once, in wire order");
}

#[test]
fn the_players_own_cast_waits_for_nothing() {
    let mut app = app(1);
    let now = Instant::now();
    let new = vec![packet(1), cast(9, 2), cast(ME, 3), packet(4), packet(5)];
    assert_eq!(frame(&mut app, new, now), [1, 2, 3]);
    assert_eq!(frame(&mut app, vec![cast(ME, 6), packet(7)], now), [4, 5, 6]);
    assert_eq!(frame(&mut app, vec![], now), [7]);
}

#[test]
fn a_sessions_end_holds_nothing_back() {
    let mut app = app(1);
    let end = SessionEvent::Disconnected { reason: String::new(), end: SessionEnd::Lost };
    let new = vec![packet(1), packet(2), end, packet(3)];
    assert_eq!(frame(&mut app, new, Instant::now()), [1, 2, 2000, 3]);
}

#[test]
fn nothing_is_held_out_of_the_world_or_once_switched_off() {
    for off in [false, true] {
        let mut app = app(1);
        let now = Instant::now();
        assert_eq!(frame(&mut app, vec![packet(1), packet(2), packet(3)], now), [1]);
        if off {
            app.world_mut().resource_mut::<Packets>().budget = Duration::ZERO;
        } else {
            app.insert_resource(State::new(ClientState::CharSelect));
        }
        assert_eq!(frame(&mut app, vec![packet(4)], now), [2, 3, 4]);
    }
}

#[test]
fn the_setting_reads_milliseconds_and_anything_else_as_no_limit() {
    assert_eq!(budget(" 4 "), Duration::from_millis(4));
    assert_eq!(budget("2.5"), Duration::from_micros(2500));
    assert_eq!(budget("1e9"), Duration::from_secs(1));
    for text in ["0", "-3", "", "on", "nan", "inf"] {
        assert_eq!(budget(text), Duration::ZERO, "{text}");
    }
}
