//! ClassicAPI's generic power events (`src/unit/PowerEvents.cpp`): `UNIT_POWER_UPDATE` and
//! `UNIT_POWER_FREQUENT` on each power slot, `UNIT_MAXPOWER` on each max-power slot, all
//! `(unit, powerToken)` and once per token of the unit. The DLL's observers join the unit type's
//! list beside the engine's, so they run on the same field changes, after the engine's own
//! per-type event: the core's notice hook runs them right after each notice's signals. 1.12
//! predicts no power, so every change is a server update and FREQUENT fires with UPDATE.
//!
//! Also `Group::MemberEvents`' half for a stats packet (`SMSG_PARTY_MEMBER_STATS`): after the
//! engine's record signals, the power events by 3.80.2's raiser (a status change raises them only
//! when the dead or ghost bit flips, and only then drops the power change), `UNIT_CONNECTION
//! (unit, isConnected)` for an online flip in a partial packet (the full one stores the bit
//! alone), `UNIT_AREA_CHANGED(unit)` for a zone change, and the pet's power events. The group
//! list's flips are `ui/lua/unitevents.lua`'s.

use benilla_ui::script::ScriptValue as V;

use crate::field_watch::FieldNotice;
use benilla_ui::script::UiScript;

pub(crate) fn build(app: &mut bevy::prelude::App) {
    use bevy::prelude::IntoScheduleConfigs;
    app.add_systems(bevy::prelude::Update, visibility);
    app.add_systems(bevy::prelude::Update, (unselectable, forget, forget_last, targetable, reticle, reticle_fire).chain());
    if let Ok(mut h) = crate::ui_unit::field_events::OCTO_NOTICE_FIRED.write() {
        *h = Some(notice_fired);
    }
    if let Ok(mut h) = crate::ui_party::net::OCTO_MEMBER_STATS.write() {
        *h = Some(member_stats);
    }
}

/// [`FieldNotice::Octo`] tags.
const TAG_POWER: u16 = 1;
const TAG_MAXPOWER: u16 = 2;
const TAG_CONNECTION: u16 = 3;
const TAG_AREA: u16 = 4;

fn member_stats(
    member: u64,
    full: bool,
    old: &benilla_protocol::messages::PartyMemberStatsInfo,
    new: &benilla_protocol::messages::PartyMemberStatsInfo,
    out: &mut Vec<FieldNotice>,
) {
    use benilla_protocol::messages::member_status::{DEAD, GHOST, ONLINE};
    fn differ<T: PartialEq + Default + Copy>(a: Option<T>, b: Option<T>) -> bool {
        a.unwrap_or_default() != b.unwrap_or_default()
    }
    let mut push = |guid: u64, tag: u16, arg: u32| out.push(FieldNotice::Octo { guid, tag, args: [arg, 0, 0] });
    let power = u32::from(new.power_type.unwrap_or(0));
    let mut power_moved = differ(old.cur_power, new.cur_power);
    let flips = old.status.unwrap_or(0) ^ new.status.unwrap_or(0);
    if flips != 0 {
        if flips & (DEAD | GHOST) != 0 {
            push(member, TAG_POWER, power);
            power_moved = false;
        }
        if flips & ONLINE != 0 && !full {
            push(member, TAG_CONNECTION, u32::from(new.status.unwrap_or(0) & ONLINE != 0));
        }
    }
    if power_moved {
        push(member, TAG_POWER, power);
    }
    if differ(old.max_power, new.max_power) {
        push(member, TAG_MAXPOWER, power);
    }
    if differ(old.zone, new.zone) {
        push(member, TAG_AREA, 0);
    }
    let pet = new.pet_guid.unwrap_or(0);
    if pet == 0 {
        return;
    }
    let pet_power = u32::from(new.pet_power_type.unwrap_or(0));
    if differ(old.pet_cur_power, new.pet_cur_power) {
        push(pet, TAG_POWER, pet_power);
    }
    if differ(old.pet_max_power, new.pet_max_power) {
        push(pet, TAG_MAXPOWER, pet_power);
    }
}

/// The bridge ids of `UNIT_FIELD_POWER1..5` and `UNIT_FIELD_MAXPOWER1..5`: the slot is the type.
const POWER1: u16 = 17;
const MAXPOWER1: u16 = 23;

/// `Unit::Power::TypeToken` for 1.12's five slots.
fn type_token(slot: u16) -> Option<&'static str> {
    Some(match slot {
        0 => "MANA",
        1 => "RAGE",
        2 => "FOCUS",
        3 => "ENERGY",
        4 => "HAPPINESS",
        _ => return None,
    })
}

/// `Unit::Signal::Fire`: each event once per token of the unit, `arg1` the token, then `rest`.
fn signal(script: &mut UiScript, guid: u64, events: &[&str], rest: &[V]) {
    let tokens = script.unit_tokens_of(guid);
    for event in events {
        for unit in &tokens {
            let mut args = vec![V::Str(unit.clone())];
            args.extend(rest.iter().cloned());
            script.fire_event(event, args);
        }
        script.octo_guid_event(event, guid, rest);
    }
}

fn notice_fired(script: &mut UiScript, notice: FieldNotice) {
    if let FieldNotice::Octo { guid, tag, args } = notice {
        let arg = args[0];
        use crate::field_watch::octo_tag;
        let int = |v: u32| V::Int(i64::from(v));
        match tag {
            // `QUEST_ACCEPTED(questLogIndex, questID)` once the quest is in the log, which
            // `ui/lua/unitevents.lua` finds (and waits for, on a cold quest cache).
            octo_tag::QUEST_ACCEPTED => {
                script.fire_event("CLASSICAPI_QUEST_ACCEPTED", vec![int(arg)]);
                return;
            }
            octo_tag::QUEST_REMOVED => {
                script.fire_event("QUEST_REMOVED", vec![int(arg)]);
                return;
            }
            // The packet's first four uint32s less the constant: questID, experience, money.
            // `PLAYER_EQUIPMENT_CHANGED(equipmentSlot, hasCurrent)`, after the inventory
            // watcher's run at the seat (`src/player/Equipment.cpp`).
            octo_tag::EQUIPMENT_CHANGED => {
                script.fire_event("PLAYER_EQUIPMENT_CHANGED", vec![int(arg), V::Bool(args[1] != 0)]);
                super::gear::equipment_changed(arg);
                return;
            }
            octo_tag::QUEST_TURNED_IN => {
                script.fire_event("QUEST_TURNED_IN", vec![int(args[0]), int(args[1]), int(args[2])]);
                return;
            }
            _ => {}
        }
        // A stats packet's signals reach every token naming the member, with no watcher of its
        // own (`0x515e50`, as the engine's record signals).
        let power = || type_token(arg as u16).map(|t| V::Str(t.to_string()));
        match tag {
            TAG_POWER => {
                if let Some(t) = power() {
                    signal(script, guid, &["UNIT_POWER_UPDATE", "UNIT_POWER_FREQUENT"], &[t]);
                }
            }
            TAG_MAXPOWER => {
                if let Some(t) = power() {
                    signal(script, guid, &["UNIT_MAXPOWER"], &[t]);
                }
            }
            TAG_CONNECTION => signal(script, guid, &["UNIT_CONNECTION"], &[V::Bool(arg != 0)]),
            TAG_AREA => signal(script, guid, &["UNIT_AREA_CHANGED"], &[]),
            _ => {}
        }
        return;
    }
    // `MAP_EXPLORATION_UPDATED`, after the engine's explored-bytes watcher (`src/map/MapExploration.cpp`).
    if matches!(notice, FieldNotice::ExploredZones) {
        script.fire_event("MAP_EXPLORATION_UPDATED", Vec::new());
        return;
    }
    let (guid, events, slot): (u64, &[&str], u16) = match notice {
        FieldNotice::Unit { guid, id } if (POWER1..POWER1 + 4).contains(&id) => {
            (guid, &["UNIT_POWER_UPDATE", "UNIT_POWER_FREQUENT"], id - POWER1)
        }
        // The happiness slot's watch carries its own notice.
        FieldNotice::Happiness { guid, old, new } if old != new => {
            (guid, &["UNIT_POWER_UPDATE", "UNIT_POWER_FREQUENT"], 4)
        }
        FieldNotice::Unit { guid, id } if (MAXPOWER1..MAXPOWER1 + 5).contains(&id) => {
            (guid, &["UNIT_MAXPOWER"], id - MAXPOWER1)
        }
        _ => return,
    };
    let Some(token) = type_token(slot) else { return };
    if !script.unit_has_field_watchers(guid) {
        return;
    }
    // Event by event, each once per token, as the DLL's `Signal` loops.
    signal(script, guid, events, &[V::Str(token.to_string())]);
}

/// `UNIT_VISIBILITY_CHANGED(unit, isVisible)` (`src/unit/VisibilityEvent.cpp`): a unit came into
/// the client's view or left it, `isVisible` the unit lookup at the fire, once per token naming
/// the unit then (a unit that left keeps the tokens that name it out of view: `partyN`). The DLL
/// notes the units its three lifecycle co-hooks see and fires on the world tick; here the units
/// held this frame are compared with the last frame's. A loading screen fires nothing: the table
/// is rebuilt behind it, and `PLAYER_ENTERING_WORLD` says so.
fn visibility(
    me: bevy::prelude::Res<crate::net::SelfGuid>,
    units: bevy::prelude::Query<(&crate::net::Guid, &crate::net::ObjectStore)>,
    mut shown: bevy::prelude::Local<Option<std::collections::HashSet<u64>>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    if me.0.is_none() {
        *shown = None;
        return;
    }
    let now: std::collections::HashSet<u64> =
        units.iter().filter(|(_, s)| s.is_unit()).map(|(g, _)| g.0).collect();
    let Some(was) = shown.replace(now) else { return };
    let now = shown.as_ref().expect("just set");
    let mut fire: Vec<(u64, bool)> = now.difference(&was).map(|&g| (g, true)).collect();
    fire.extend(was.difference(now).map(|&g| (g, false)));
    if fire.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for (guid, visible) in fire {
            signal(script, guid, &["UNIT_VISIBILITY_CHANGED"], &[V::Bool(visible)]);
        }
    });
}

/// The units whose `UNIT_FLAG_NOT_SELECTABLE` flipped this frame, with whether it is now set.
static FLIPPED: std::sync::Mutex<Vec<(u64, bool)>> = std::sync::Mutex::new(Vec::new());

fn flipped() -> Vec<(u64, bool)> {
    FLIPPED.lock().map(|f| f.clone()).unwrap_or_default()
}

/// `UNIT_TARGETABLE_CHANGED(unit)` (`src/unit/Targetable.cpp`): the unit's not-selectable flag
/// flipped. Gaining it first forgets the unit: the target ([`forget`]), the last target
/// ([`forget_last`]) and the focus; the soft targets are picked anew each frame. Then the event,
/// once per token of the unit ([`targetable`]). A unit's first sight is no flip.
fn unselectable(
    changed: bevy::prelude::Query<
        (bevy::prelude::Entity, &crate::net::Guid, &crate::net::ObjectStore),
        bevy::prelude::Changed<crate::net::ObjectStore>,
    >,
    mut gone: bevy::prelude::RemovedComponents<crate::net::ObjectStore>,
    mut seen: bevy::prelude::Local<std::collections::HashMap<bevy::prelude::Entity, bool>>,
) {
    for e in gone.read() {
        seen.remove(&e);
    }
    let mut out = Vec::new();
    for (e, guid, store) in &changed {
        if !store.is_unit() {
            continue;
        }
        let now = store.0.unit_flags() & (1 << 25) != 0;
        if seen.insert(e, now).is_some_and(|was| was != now) {
            out.push((guid.0, now));
        }
    }
    if let Ok(mut f) = FLIPPED.lock() {
        *f = out;
    }
}

fn forget(mut vm: crate::script_calls::VmWith<()>) {
    let gained: Vec<u64> = flipped().into_iter().filter(|f| f.1).map(|f| f.0).collect();
    if gained.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for guid in gained {
            let _ = script.run(&format!(
                "if UnitGUID('target') == '0x{guid:016X}' then ClearTarget() end \
                 if UnitGUID('focus') == '0x{guid:016X}' and ClearFocus then ClearFocus() end"
            ));
        }
    });
}

fn forget_last(mut selection: bevy::prelude::ResMut<crate::target::Selection>) {
    if let Some(last) = selection.last {
        if flipped().contains(&(last, true)) {
            selection.last = None;
        }
    }
}

fn targetable(mut vm: crate::script_calls::VmWith<()>) {
    let units = flipped();
    if units.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for (guid, _) in units {
            signal(script, guid, &["UNIT_TARGETABLE_CHANGED"], &[]);
        }
    });
}

/// What [`reticle`] found for [`reticle_fire`]: the spell, and whether its targeting was called off.
static RETICLE: std::sync::Mutex<Option<(u32, bool)>> = std::sync::Mutex::new(None);

/// `PollReticle` (`src/spell/CastEvents.cpp`): a spell began to wait for its target, or stopped
/// waiting without being cast.
fn reticle(
    targeting: bevy::prelude::Res<crate::spell::targeting::SpellTargeting>,
    mut up: bevy::prelude::Local<Option<u32>>,
) {
    use std::sync::atomic::Ordering::Relaxed;
    let placed = &crate::spell::targeting::OCTO_PLACED;
    let found = match (*up, targeting.spell()) {
        (None, Some(spell)) => {
            *up = Some(spell);
            placed.store(0, Relaxed);
            Some((spell, false))
        }
        (Some(spell), None) => {
            *up = None;
            (placed.swap(0, Relaxed) != spell).then_some((spell, true))
        }
        _ => None,
    };
    if let Ok(mut r) = RETICLE.lock() {
        *r = found;
    }
}

fn reticle_fire(mut vm: crate::script_calls::VmWith<()>) {
    let Some((spell, clear)) = RETICLE.lock().ok().and_then(|mut r| r.take()) else { return };
    vm.run(|script| {
        if let Some(script) = script {
            let _ = script.run(&format!("__classicapi_reticle({clear}, {spell})"));
        }
    });
}
