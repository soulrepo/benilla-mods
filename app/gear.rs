//! ClassicAPI's gear and bag events, app half:
//!
//! - `PLAYER_EQUIPMENT_CHANGED(slot, hasCurrent)` (`src/player/Equipment.cpp`): the core raises
//!   [`octo_tag::EQUIPMENT_CHANGED`] after the inventory watcher's run at an equipment seat; the
//!   hook fires it there and marks a weapon slot.
//! - `WEAPON_SLOT_CHANGED`: a marked main hand, off hand or ranged slot (not a relic slot), once
//!   per frame.
//! - `WEAPON_ENCHANT_CHANGED` (`src/item/WeaponEnchant.cpp`): an equipped weapon's enchantment
//!   fields moved, or `SMSG_ITEM_ENCHANT_TIME_UPDATE` named its temporary slot; once per frame.
//! - `BAG_NEW_ITEMS_UPDATED` and `C_NewItems` (`src/item/NewItems.cpp`): an item push to the
//!   player marks the item it landed on, resolved once the item is in its seat; the UI half reads
//!   the marked seats ([`NEW_SEATS`]).
//!
//! `UPDATE_INVENTORY_DURABILITY` is the core's, after every alert recompute, and
//! `BAG_UPDATE_DELAYED` the Lua half's (`ui/lua/unitevents.lua`).

use std::collections::HashSet;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use bevy::prelude::*;
use benilla_protocol::ObjectFields;
use benilla_ui::script::octo_mods::classicapi::newitems::{NewItemsRequest, NEW_REQUESTS, NEW_SEATS};

use crate::net::handlers::NetHandlerApp as _;

pub(super) fn build(app: &mut App) {
    use benilla_protocol::SessionEventKind as K;
    app.init_resource::<Gear>()
        .net_handler(K::ItemPushResult, on_push)
        .net_handler(K::ItemEnchantTime, on_enchant_time)
        .add_systems(Update, gear_tick);
}

/// The weapon slots (0-based 15, 16, 17) the equipment hook marked since the last frame.
pub(super) static WEAPON_MARKS: AtomicU8 = AtomicU8::new(0);

/// `PLAYER_EQUIPMENT_CHANGED`'s slot is 1-based; mark the weapon slots for the frame's fire.
pub(super) fn equipment_changed(slot: u32) {
    if (16..=18).contains(&slot) {
        WEAPON_MARKS.fetch_or(1 << (slot - 16), Relaxed);
    }
}

const NEW_MAX: usize = 50;
const STACKED: u32 = u32::MAX;

struct Pending {
    player: u64,
    bag: u8,
    slot: u32,
    entry: u32,
    stacks: Vec<(u64, u32)>,
}

#[derive(Resource, Default)]
struct Gear {
    enchant_dirty: bool,
    enchants: [(u64, [(i32, u32); 7]); 3],
    pending: Vec<Pending>,
    new: HashSet<u64>,
}

/// The guid in flat seat `n` of the player's array.
fn seat_guid(me: &ObjectFields, n: u8) -> u64 {
    match n {
        0..=22 => me.player_inv_slot(n),
        23..=38 => me.player_pack_slot(n - 23),
        39..=62 => me.player_bank_slot(n - 39),
        63..=68 => me.player_bank_bag_slot(n - 63),
        69..=80 => me.player_buyback_slot(n - 69),
        81..=112 => me.player_keyring_slot(n - 81),
        _ => None,
    }
    .unwrap_or(0)
}

/// The container a push names (255 the player's own array, else its bag seat): the guids of its
/// slots, in order.
fn push_inventory(me: &ObjectFields, bag: u8, lookup: &dyn Fn(u64) -> Option<ObjectFields>) -> Option<Vec<u64>> {
    if bag == 255 {
        return Some((0..113).map(|n| seat_guid(me, n)).collect());
    }
    let c = lookup(seat_guid(me, bag)).filter(|f| f.is_container())?;
    let n = c.container_num_slots().unwrap_or(0).min(36) as u8;
    Some((0..n).map(|j| c.container_slot(j).unwrap_or(0)).collect())
}

fn on_push(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    index: Res<crate::net::GuidIndex>,
    stores: Query<&crate::net::ObjectStore>,
    mut gear: ResMut<Gear>,
) {
    let benilla_protocol::SessionEvent::ItemPushResult(p) = ev else { return };
    // A group member's loot, sent to the whole group.
    let Some(me_guid) = me.0.filter(|&g| g != 0 && g == p.player_guid) else { return };
    let lookup = |g: u64| index.0.get(&g).and_then(|&e| stores.get(e).ok()).map(|s| s.0.clone());
    let Some(me_fields) = lookup(me_guid) else { return };
    let mut pending = Pending { player: me_guid, bag: p.bag_slot, slot: p.item_slot, entry: p.item_entry, stacks: Vec::new() };
    if p.item_slot == STACKED {
        let Some(inv) = push_inventory(&me_fields, p.bag_slot, &lookup) else { return };
        for g in inv.into_iter().filter(|&g| g != 0) {
            if let Some(f) = lookup(g).filter(|f| f.object_entry() == Some(p.item_entry)) {
                pending.stacks.push((g, f.item_stack_count().unwrap_or(0)));
            }
        }
        if pending.stacks.is_empty() {
            return;
        }
    }
    if let Some(q) = gear.pending.iter_mut().find(|q| {
        q.player == pending.player && q.bag == pending.bag && q.slot == pending.slot && q.entry == pending.entry
    }) {
        *q = pending;
    } else {
        gear.pending.push(pending);
    }
}

fn on_enchant_time(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    index: Res<crate::net::GuidIndex>,
    stores: Query<&crate::net::ObjectStore>,
    mut gear: ResMut<Gear>,
) {
    let benilla_protocol::SessionEvent::ItemEnchantTime { item_guid, slot, .. } = ev else { return };
    if slot != 1 {
        return;
    }
    let me_fields = me.0.and_then(|g| index.0.get(&g)).and_then(|&e| stores.get(e).ok());
    if me_fields.is_some_and(|m| (15..18).any(|n| seat_guid(&m.0, n) == item_guid)) {
        gear.enchant_dirty = true;
    }
}

/// The classes whose slot 18 holds a relic (ChrClasses' relic flag): paladin, shaman, druid.
fn has_relic_slot(class: u8) -> bool {
    matches!(class, 2 | 7 | 11)
}

fn gear_tick(
    me: Res<crate::net::SelfGuid>,
    index: Res<crate::net::GuidIndex>,
    stores: Query<&crate::net::ObjectStore>,
    mut gear: ResMut<Gear>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let lookup = |g: u64| index.0.get(&g).and_then(|&e| stores.get(e).ok()).map(|s| &s.0);
    let Some(me_guid) = me.0 else {
        gear.pending.clear();
        WEAPON_MARKS.store(0, Relaxed);
        return;
    };
    let Some(me_fields) = lookup(me_guid) else { return };
    let mut fire: Vec<&str> = Vec::new();

    // WEAPON_SLOT_CHANGED.
    let marks = WEAPON_MARKS.swap(0, Relaxed);
    let relic = has_relic_slot(me_fields.unit_class().unwrap_or(0));
    if marks & 0b011 != 0 || (marks & 0b100 != 0 && !relic) {
        fire.push("WEAPON_SLOT_CHANGED");
    }

    // WEAPON_ENCHANT_CHANGED: the enchantment watcher on the same item in a weapon seat.
    for (i, n) in (15u8..18).enumerate() {
        let g = seat_guid(me_fields, n);
        let mut now = [(0i32, 0u32); 7];
        if let Some(f) = (g != 0).then(|| lookup(g)).flatten() {
            for (s, cell) in now.iter_mut().enumerate() {
                *cell = (f.item_enchant(s as u8).unwrap_or(0), f.item_enchant_charges(s as u8));
            }
        }
        let (was_guid, was) = gear.enchants[i];
        if was_guid == g && g != 0 && was != now {
            gear.enchant_dirty = true;
        }
        gear.enchants[i] = (g, now);
    }
    if std::mem::take(&mut gear.enchant_dirty) {
        fire.push("WEAPON_ENCHANT_CHANGED");
    }

    // C_NewItems: the pushes whose item is now in place.
    let mut added = 0;
    let Gear { pending, new, .. } = &mut *gear;
    pending.retain(|p| {
        if p.player != me_guid {
            return false;
        }
        let Some(inv) = push_inventory(me_fields, p.bag, &|g| lookup(g).cloned()) else { return true };
        let mut add = |g: u64| {
            if g != 0 && new.len() < NEW_MAX && new.insert(g) {
                added += 1;
            }
        };
        if p.slot != STACKED {
            let Some(f) = inv.get(p.slot as usize).and_then(|&g| lookup(g).map(|f| (g, f))) else { return true };
            if f.1.object_entry() == Some(p.entry) {
                add(f.0);
            }
            return false;
        }
        for &(g, count) in &p.stacks {
            if lookup(g).is_some_and(|f| f.item_stack_count().unwrap_or(0) > count) {
                add(g);
                return false;
            }
        }
        true
    });
    for req in std::mem::take(&mut *NEW_REQUESTS.lock().unwrap()) {
        match req {
            NewItemsRequest::ClearAll => new.clear(),
            NewItemsRequest::Remove(bag, slot) => {
                if let Some(g) = bag_slot_guid(me_fields, bag, slot, &lookup) {
                    new.remove(&g);
                }
            }
        }
    }
    // The seats holding a new item, as `(bag, slot)` the bag functions number them.
    let mut seats = Vec::new();
    if !new.is_empty() {
        let mut each = |bag: i32, slots: &mut dyn Iterator<Item = u64>| {
            for (j, g) in slots.enumerate() {
                if g != 0 && new.contains(&g) {
                    seats.push((bag, j as i32 + 1));
                }
            }
        };
        each(0, &mut (23..39).map(|n| seat_guid(me_fields, n)));
        each(-1, &mut (39..63).map(|n| seat_guid(me_fields, n)));
        each(-2, &mut (81..113).map(|n| seat_guid(me_fields, n)));
        for (bag, seat) in (1..5).zip(19u8..23).chain((5..11).zip(63u8..69)) {
            if let Some(c) = lookup(seat_guid(me_fields, seat)).filter(|f| f.is_container()) {
                let n = c.container_num_slots().unwrap_or(0).min(36) as u8;
                each(bag, &mut (0..n).map(|j| c.container_slot(j).unwrap_or(0)));
            }
        }
    }
    *NEW_SEATS.lock().unwrap() = seats;
    for _ in 0..added {
        fire.push("BAG_NEW_ITEMS_UPDATED");
    }

    if fire.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for event in fire {
            script.fire_event(event, Vec::new());
        }
    });
}

/// The item guid in bag `bag`'s slot `slot` (1-based), numbered as the bag functions number them.
fn bag_slot_guid<'a>(me: &ObjectFields, bag: i32, slot: i32, lookup: &dyn Fn(u64) -> Option<&'a ObjectFields>) -> Option<u64> {
    let j = u8::try_from(slot - 1).ok()?;
    let seat = |base: u8, n: u8| (j < n).then(|| seat_guid(me, base + j));
    let g = match bag {
        0 => seat(23, 16)?,
        -1 => seat(39, 24)?,
        -2 => seat(81, 32)?,
        1..=4 | 5..=10 => {
            let s = if bag <= 4 { 18 + bag as u8 } else { 58 + bag as u8 };
            let c = lookup(seat_guid(me, s)).filter(|f| f.is_container())?;
            c.container_slot(j)?
        }
        _ => return None,
    };
    (g != 0).then_some(g)
}
