//! What `ui/last.rs` asks of the world: loot requests, the loose target, the held swim commands.

use std::sync::atomic::Ordering::Relaxed;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::last::{
    AuctionOpenNow, LooseNow, LootNow, DIRECTION_DONE, LOOT, LOOT_BUSY, VERTICAL,
};
use benilla_ui::script::octo_mods::classicapi::soft::{SOFT_ENEMY, SOFT_FRIEND, SOFT_INTERACT};

use crate::net::{ClientCommand, GuidIndex, NetCommands, ObjectStore, SelfPlayer};
use crate::target::{Selection, OCTO_DIRECTIONAL, OCTO_LOOSE};

/// `UNIT_DYNFLAG_LOOTABLE` and `UNIT_FLAG_NOT_SELECTABLE`.
const LOOTABLE: u32 = 0x1;
const NOT_SELECTABLE: u32 = 0x0200_0000;
/// `kStepTimeoutTicks`, 180 of them, in seconds.
const OPEN_TIMEOUT: f32 = 3.0;

pub(crate) fn build(app: &mut App) {
    app.init_resource::<Retarget>().add_systems(Update, (loot, direction, (loose, retarget).chain()));
}

#[derive(SystemParam)]
pub(crate) struct LastLive<'w, 's> {
    selection: Option<Res<'w, Selection>>,
    index: Option<Res<'w, GuidIndex>>,
    me: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
    stores: Query<'w, 's, &'static ObjectStore>,
    player: Option<Res<'w, crate::player::Player>>,
    window: Option<Res<'w, crate::ui_loot::LootState>>,
    auction: Option<Res<'w, crate::ui_auction::AuctionOpen>>,
}

impl LastLive<'_, '_> {
    pub(crate) fn answer(&self, ask: &mut LiveAsk<'_>) -> bool {
        ask.answer(|_: &LooseNow| {
            let held = self.selection.as_deref()?.guid;
            Some(held.is_some_and(|g| g == OCTO_LOOSE.load(Relaxed)))
        }) || ask.answer(|_: &AuctionOpenNow| Some(self.auction.as_deref()?.auctioneer.is_some()))
            || ask.answer(|q: &LootNow| Some((self.can_loot(q.0).unwrap_or(false), self.open(q.0))))
    }

    fn open(&self, guid: u64) -> bool {
        self.window.as_deref().is_some_and(|w| w.source() == Some(guid))
    }

    /// The engine's sender with its distance check off: a lootable unit, on foot and standing.
    fn can_loot(&self, guid: u64) -> Option<bool> {
        let unit = self.stores.get(*self.index.as_deref()?.0.get(&guid)?).ok()?;
        let moving = self.player.as_deref()?.move_flags() & crate::creature_anim::move_flags::INTEGRATED != 0;
        Some(
            unit.is_unit()
                && unit.0.unit_dynamic_flags() & LOOTABLE != 0
                && self.me.single().ok()?.0.unit_mount_display_id() == 0
                && !moving,
        )
    }
}

/// `C_Loot.LootUnit` and `LootUnitItem`: the request, and the one item once its window is open.
fn loot(
    net: Option<Res<NetCommands>>,
    window: Option<Res<crate::ui_loot::LootState>>,
    latch: Option<ResMut<crate::ui_loot::LootLatch>>,
    time: Res<Time>,
    mut wait: Local<Option<(u64, u32, f32)>>,
) {
    let asked = LOOT.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    if asked.is_empty() && wait.is_none() {
        return;
    }
    let (Some(net), Some(window), Some(mut latch)) = (net, window, latch) else {
        *wait = None;
        LOOT_BUSY.store(false, Relaxed);
        return;
    };
    for (guid, item) in asked {
        if window.source() != Some(guid) {
            let _ = net.0.send(ClientCommand::Loot { guid });
            latch.0 = Some(guid);
        }
        if let Some(item) = item {
            *wait = Some((guid, item, time.elapsed_secs()));
        }
    }
    let Some((guid, item, since)) = *wait else { return };
    if window.source() == Some(guid) {
        if let Some(slot) = window.octo_slot_of(item) {
            let _ = net.0.send(ClientCommand::AutostoreLootItem { slot });
        }
    } else if time.elapsed_secs() - since < OPEN_TIMEOUT {
        return;
    } else {
        latch.clear_for(guid);
    }
    *wait = None;
    LOOT_BUSY.store(false, Relaxed);
}

/// The held swim commands, and the unit `TargetDirection*` holds: let go at
/// `TargetDirectionFinished`, or once it is gone or can't be selected.
fn direction(
    index: Option<Res<GuidIndex>>,
    stores: Query<&ObjectStore>,
    group: Option<Res<crate::ui_party::GroupState>>,
) {
    crate::player::OCTO_VERTICAL.store(VERTICAL.load(Relaxed), Relaxed);
    let done = DIRECTION_DONE.swap(false, Relaxed);
    let held = OCTO_DIRECTIONAL.load(Relaxed);
    if held == 0 {
        return;
    }
    let unit = index.and_then(|i| i.0.get(&held).copied()).and_then(|e| stores.get(e).ok());
    let free = match unit {
        Some(u) => u.0.unit_flags() & NOT_SELECTABLE != 0,
        None => !group.is_some_and(|g| g.party_or_raid_member(held)),
    };
    if done || free {
        OCTO_DIRECTIONAL.store(0, Relaxed);
    }
}

/// `Target::Reason`: with nothing chosen, the target follows the soft enemy (`SoftTargetForce` 1)
/// or friend (2), loosely; a loose target goes when it is no soft target, or out of reach, and
/// one attacked is chosen.
#[allow(clippy::too_many_arguments)]
fn loose(
    selection: Option<Res<Selection>>,
    cvars: Option<Res<crate::cvars::Cvars>>,
    index: Option<Res<GuidIndex>>,
    me: Query<(Entity, &Transform), With<SelfPlayer>>,
    bodies: Query<&Transform>,
    edits: Option<Res<crate::creature_anim::UnitEdits>>,
    range: Option<Res<crate::target::TabRange>>,
    mut forced: Local<bool>,
    mut told: Local<u64>,
    mut turn: ResMut<Retarget>,
) {
    let (Some(selection), Some(cvars)) = (selection, cvars) else { return };
    let target = selection.guid.unwrap_or(0);
    let (enemy, friend) = (SOFT_ENEMY.load(Relaxed), SOFT_FRIEND.load(Relaxed));
    let mut held = OCTO_LOOSE.load(Relaxed);
    let num = |name: &str, or: f32| cvars.get(name).map(crate::cvars::record_float).unwrap_or(or) as i32;
    if held != 0 {
        let attacked = me.single().ok().and_then(|m| edits.as_deref()?.attack_target(m.0)) == Some(held);
        if held != target || attacked {
            OCTO_LOOSE.store(0, Relaxed);
            held = 0;
        }
    }
    // A loose target asked for by name is chosen, which its listeners hear.
    let promoted = *told != 0 && held == 0 && target == *told;
    let mut set = None;
    if held != 0 {
        let gone = match index.as_deref().and_then(|i| bodies.get(*i.0.get(&held)?).ok()) {
            None => true,
            Some(_) if *forced => ![enemy, friend, SOFT_INTERACT.load(Relaxed)].contains(&held),
            Some(at) => {
                let reach = range.as_deref().map_or(crate::target::TabRange::default().0, |r| r.0);
                me.single().is_ok_and(|m| m.1.translation.distance(at.translation) > reach)
            }
        };
        if gone {
            set = Some(0);
        }
    }
    if set.is_none() && (target == 0 || held != 0) {
        let force = num("SoftTargetForce", 1.0);
        for (bit, soft, arc) in [(1, enemy, "SoftTargetEnemyArc"), (2, friend, "SoftTargetFriendArc")] {
            if force & bit == 0 || soft == target {
                continue;
            }
            if soft != 0 {
                set = Some(soft);
            } else if num(arc, 2.0) == 0 {
                set = (target != 0).then_some(0);
            } else {
                continue;
            }
            break;
        }
    }
    if set.is_none() && !promoted {
        *told = held;
        return;
    }
    turn.0 = Some(set);
    if let Some(guid) = set {
        *forced = guid != 0;
        held = guid;
    }
    *told = held;
}

/// What [`loose`] found for the script to do: a target to take (0 clears it), or only the event a
/// loose target's choosing fires.
#[derive(Resource, Default)]
struct Retarget(Option<Option<u64>>);

fn retarget(mut turn: ResMut<Retarget>, mut vm: crate::script_calls::VmWith<()>) {
    if turn.0.is_none() {
        return;
    }
    let Some(set) = turn.0.take() else { return };
    vm.run(|script| {
        let Some(script) = script else { return };
        match set {
            Some(0) => drop(script.run("ClearTarget()")),
            Some(guid) => drop(script.run(&format!("TargetUnit(\"0x{guid:016X}\")"))),
            None => script.fire_event("PLAYER_TARGET_CHANGED", vec![]),
        }
    });
    if let Some(guid) = set {
        OCTO_LOOSE.store(guid, Relaxed);
    }
}
