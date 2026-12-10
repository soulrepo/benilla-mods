//! The app half of `ui/sysinfo.rs`: the monitor list (`Screen::Monitor`), and
//! `C_PlayerInfo.RequestLoadPlayerDataByGUID`'s name queries (`Player::Info` over
//! `Cache::QueryLoad`), each request answered by one `PLAYER_DATA_LOAD_RESULT(guid, success)`.

use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor};

use benilla_ui::script::octo_mods::classicapi::sysinfo::{MONITORS, PLAYER_WANT};
use benilla_ui::script::ScriptValue as V;

/// `Cache::QueryLoad`'s resend: a query unanswered this long is sent again, and after this many
/// sends the load fails.
const RESEND_SECS: f64 = 5.0;
const SENDS: u32 = 3;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (monitors, player_loads, fire).chain());
}

fn monitors(list: Query<(&Monitor, Has<PrimaryMonitor>)>) {
    let now: Vec<(String, u32, u32, bool)> = list
        .iter()
        .map(|(m, primary)| (m.name.clone().unwrap_or_default(), m.physical_width, m.physical_height, primary))
        .collect();
    if let Ok(mut held) = MONITORS.lock() {
        if *held != now {
            *held = now;
        }
    }
}

/// A load in flight: the guid, the requests waiting on it, when it was last sent, the sends.
#[derive(Default)]
struct Loads(Vec<(u64, u32, f64, u32)>);

/// Results owed, fired by [`fire`] with the VM alone.
static DONE: std::sync::Mutex<Vec<(u64, bool, u32)>> = std::sync::Mutex::new(Vec::new());

fn player_loads(
    names: Option<Res<crate::names::NameCache>>,
    commands: Option<Res<crate::net::NetCommands>>,
    time: Res<Time<Real>>,
    mut loads: Local<Loads>,
) {
    if let Ok(mut w) = PLAYER_WANT.lock() {
        for (guid, n) in w.drain(..) {
            match loads.0.iter_mut().find(|l| l.0 == guid) {
                Some(l) => l.1 += n,
                None => loads.0.push((guid, n, f64::NEG_INFINITY, 0)),
            }
        }
    }
    let (Some(names), Some(commands)) = (names, commands) else { return };
    let now = time.elapsed_secs_f64();
    let mut done = Vec::new();
    loads.0.retain_mut(|(guid, n, sent, sends)| {
        if names.resolve_player(*guid, crate::query_cache::Ask::Read).is_some_and(|s| !s.is_empty()) {
            done.push((*guid, true, *n));
            return false;
        }
        if names.player_answered_unknown(*guid) || (*sends >= SENDS && now - *sent >= RESEND_SECS) {
            done.push((*guid, false, *n));
            return false;
        }
        if now - *sent >= RESEND_SECS {
            names.resolve_player(*guid, crate::query_cache::Ask::Event(&commands));
            *sent = now;
            *sends += 1;
        }
        true
    });
    if !done.is_empty() {
        if let Ok(mut d) = DONE.lock() {
            d.extend(done);
        }
    }
}

fn fire(mut vm: crate::script_calls::VmWith<()>) {
    let done: Vec<(u64, bool, u32)> = match DONE.lock() {
        Ok(mut d) if !d.is_empty() => std::mem::take(&mut *d),
        _ => return,
    };
    vm.run(|script| {
        let Some(script) = script else { return };
        for (guid, ok, n) in &done {
            for _ in 0..*n {
                script.fire_event(
                    "PLAYER_DATA_LOAD_RESULT",
                    vec![V::Str(format!("0x{guid:016X}")), V::Bool(*ok)],
                );
            }
        }
    });
}
