//! `C_Loot.LootAllCorpses` / `ScanNearbyLoot`, app half: the corpse walk. Each lootable corpse
//! in reach is opened in turn (`CMSG_LOOT`), its loot read off `SMSG_LOOT_RESPONSE` (which the
//! core patch keeps from the loot window, `ui_loot::OCTO_QUIET_LOOT`), taken when asked
//! (`CMSG_LOOT_MONEY`, `CMSG_AUTOSTORE_LOOT_ITEM` per slot) and released (`CMSG_LOOT_RELEASE`).
//! The walk's end fires `LOOT_SCAN_COMPLETED`.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::classicapi::loot::{finish, push_result, take_request, ScannedCorpse};

use crate::net::ClientCommand;

/// The server's loot reach (vmangos `INTERACTION_DISTANCE`), between the two bodies' edges.
const LOOT_REACH: f32 = 5.0;
/// A corpse that does not answer within this long is skipped.
const ANSWER_TIMEOUT: f32 = 1.5;
/// `UNIT_DYNFLAG_LOOTABLE`.
const DYNFLAG_LOOTABLE: u32 = 0x1;

#[derive(Resource, Default)]
struct Walk {
    queue: VecDeque<u64>,
    /// The corpse asked, and when.
    current: Option<(u64, f32)>,
    take: bool,
    active: bool,
}

pub(super) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.init_resource::<Walk>()
        .add_systems(Update, walk)
        .net_handler(K::LootResponse, on_response);
}

fn quiet(guid: u64) {
    crate::ui_loot::OCTO_QUIET_LOOT.store(guid, Ordering::Relaxed);
}

#[allow(clippy::type_complexity)]
fn walk(
    mut w: ResMut<Walk>,
    me: Query<&Transform, With<crate::net::SelfPlayer>>,
    me_store: Query<&crate::net::ObjectStore, With<crate::net::SelfPlayer>>,
    units: Query<(&crate::net::Guid, &Transform, &crate::net::ObjectStore)>,
    net: Option<Res<crate::net::NetCommands>>,
    time: Res<Time>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let now = time.elapsed_secs();
    if let Some((take, max)) = take_request() {
        w.queue.clear();
        w.take = take;
        w.active = true;
        if let Ok(me_tf) = me.single() {
            let my_radius = me_store.single().map_or(0.0, |s| s.0.unit_bounding_radius());
            let mut found: Vec<(f32, u64)> = units
                .iter()
                .filter(|(_, _, s)| s.is_unit() && s.0.unit_dynamic_flags() & DYNFLAG_LOOTABLE != 0)
                .filter_map(|(g, tf, s)| {
                    let d = tf.translation.distance(me_tf.translation);
                    (d <= LOOT_REACH + my_radius + s.0.unit_bounding_radius()).then_some((d, g.0))
                })
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            if max > 0 {
                found.truncate(max as usize);
            }
            w.queue.extend(found.into_iter().map(|(_, g)| g));
        }
    }
    if !w.active {
        return;
    }
    // No session to send on: the walk ends with what it has.
    let Some(net) = net else {
        w.queue.clear();
        w.current = None;
        end_walk(&mut w, &mut vm);
        return;
    };
    // A corpse that never answered is skipped.
    if let Some((guid, at)) = w.current {
        if now - at < ANSWER_TIMEOUT {
            return;
        }
        let _ = net.0.send(ClientCommand::LootRelease { guid });
        w.current = None;
    }
    match w.queue.pop_front() {
        Some(guid) => {
            quiet(guid);
            let _ = net.0.send(ClientCommand::Loot { guid });
            w.current = Some((guid, now));
        }
        None => end_walk(&mut w, &mut vm),
    }
}

fn end_walk(w: &mut Walk, vm: &mut crate::script_calls::VmWith<()>) {
    w.active = false;
    quiet(0);
    finish();
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event("LOOT_SCAN_COMPLETED", Vec::new());
        }
    });
}

fn on_response(
    In(ev): In<benilla_protocol::SessionEvent>,
    mut w: ResMut<Walk>,
    net: Option<Res<crate::net::NetCommands>>,
) {
    let benilla_protocol::SessionEvent::LootResponse { guid, gold, items, .. } = ev else {
        return;
    };
    if w.current.map(|c| c.0) != Some(guid) {
        return;
    }
    push_result(ScannedCorpse {
        guid,
        coin: gold,
        items: items.iter().map(|i| (i.item_id, i.count)).collect(),
    });
    if let Some(net) = net {
        if w.take {
            if gold > 0 {
                let _ = net.0.send(ClientCommand::LootMoney);
            }
            for item in &items {
                // Rows a solo looter may take: `ALLOW_LOOT` and `OWNER`.
                // (`slot_type::ALLOW_LOOT` 0 and `OWNER` 4)
                if matches!(item.slot_type, 0 | 4) {
                    let _ = net.0.send(ClientCommand::AutostoreLootItem { slot: item.slot });
                }
            }
        }
        let _ = net.0.send(ClientCommand::LootRelease { guid });
    }
    w.current = None;
}
