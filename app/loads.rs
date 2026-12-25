//! The queue behind the record loads (`cache/QueryLoad.cpp`): requests first, then the readers'
//! misses, one query every 50 ms, sent once the player has been in the world for a second; a query
//! left unanswered goes again after 5 seconds and fails after the third. Each answer fires its
//! event: `ITEM_DATA_LOAD_RESULT` once per request and `GET_ITEM_INFO_RECEIVED` once for the
//! readers, `CREATURE_DATA_LOAD_RESULT` and `GAMEOBJECT_DATA_LOAD_RESULT` once.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_ui::script::octo_mods::classicapi::loads::{
    item_held, CreatureDisplayNow, Kind, LoadedNow, MapNow, MyBodyNow, WANT,
};
use benilla_ui::script::octo_mods::classicapi::map::{UnitWorld, UnitZone};
use benilla_ui::script::octo_mods::classicapi::modelpane::{ItemModelNow, ObjectNow, UnitDisplayNow};
use benilla_ui::script::octo_mods::classicapi::modelscene::{ModelFile, ModelFileNow};
use benilla_ui::script::ScriptValue as V;

use crate::net::{NetCommands, ObjectStore, SelfPlayer};
use crate::query_cache::Ask;

const SPACING: f64 = 0.05;
const SETTLE: f64 = 1.0;
const RESEND: f64 = 5.0;
const TIMEOUTS: u32 = 3;
/// Frames an item event waits for the interface's own copy of the record.
const COPY_FRAMES: u32 = 10;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (step, fire).chain());
}

/// The three record caches.
#[derive(SystemParam)]
pub(crate) struct Records<'w> {
    items: Option<Res<'w, crate::items::Items>>,
    names: Option<Res<'w, crate::names::NameCache>>,
    objects: Option<Res<'w, crate::go_templates::GameObjectTemplates>>,
}

impl Records<'_> {
    fn loaded(&self, kind: Kind, id: u32) -> bool {
        match kind {
            Kind::Item => self.items.as_deref().is_some_and(|i| i.template(id, 0, Ask::Read).is_some()),
            Kind::Creature => self.names.as_deref().is_some_and(|n| n.creature_record(id).is_some()),
            Kind::GameObject => self.objects.as_deref().is_some_and(|o| o.name(id).is_some()),
        }
    }

    fn refused(&self, kind: Kind, id: u32) -> bool {
        match kind {
            Kind::Item => self.items.as_deref().is_some_and(|i| i.template_answered_unknown(id)),
            Kind::Creature => {
                self.names.as_deref().is_some_and(|n| n.creature_store().answered_unknown(id))
            }
            Kind::GameObject => self.objects.as_deref().is_some_and(|o| o.template_store().answered_unknown(id)),
        }
    }

    fn send(&self, kind: Kind, id: u32, commands: &NetCommands) {
        let ask = Ask::Event(commands);
        match kind {
            Kind::Item => drop(self.items.as_deref().map(|i| i.template(id, 0, ask).is_some())),
            Kind::Creature => drop(self.names.as_deref().map(|n| n.resolve_creature(id, 0, ask).is_some())),
            Kind::GameObject => drop(self.objects.as_deref().map(|o| o.resolve_name(id, ask).is_some())),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Pending {
    requests: u32,
    implicit: bool,
    sent: Option<f64>,
    timeouts: u32,
}

#[derive(Default)]
struct Queue {
    pending: HashMap<(Kind, u32), Pending>,
    /// The requests', then the readers'. An id moved up leaves its old place behind.
    lanes: [VecDeque<(Kind, u32)>; 2],
    flying: Vec<(Kind, u32)>,
    last: f64,
    in_world: Option<f64>,
}

impl Queue {
    /// `Track`: one more waiter on a record.
    fn track(&mut self, kind: Kind, id: u32, requested: bool) {
        let key = (kind, id);
        let new = !self.pending.contains_key(&key);
        let p = self.pending.entry(key).or_default();
        let first_request = requested && p.requests == 0;
        if requested {
            p.requests += 1;
        } else {
            p.implicit = true;
        }
        if p.sent.is_none() && (new || first_request) {
            self.lanes[usize::from(!requested)].push_back(key);
        }
    }

    /// The next id to ask for; one a lane still names that is gone or flying is skipped.
    fn next(&mut self) -> Option<(Kind, u32)> {
        for lane in &mut self.lanes {
            while let Some(key) = lane.pop_front() {
                if self.pending.get(&key).is_some_and(|p| p.sent.is_none()) {
                    return Some(key);
                }
            }
        }
        None
    }
}

/// A finished load: the record, whether it came, and its waiters.
struct Done {
    kind: Kind,
    id: u32,
    ok: bool,
    requests: u32,
    implicit: bool,
    frames: u32,
}

static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());

fn step(
    records: Records,
    commands: Option<Res<NetCommands>>,
    me: Query<(), With<SelfPlayer>>,
    time: Res<Time<Real>>,
    mut q: Local<Queue>,
) {
    let now = time.elapsed_secs_f64();
    if let Ok(mut misses) = benilla_ui::script::OCTO_ITEM_MISSES.lock() {
        for id in misses.drain(..) {
            q.track(Kind::Item, id, false);
        }
    }
    if let Ok(mut want) = WANT.lock() {
        for (kind, id, requested) in want.drain(..) {
            q.track(kind, id, requested);
        }
    }
    if me.is_empty() {
        // What was in flight is lost with the world: it goes again.
        q.in_world = None;
        for key in std::mem::take(&mut q.flying) {
            if let Some(p) = q.pending.get_mut(&key) {
                p.sent = None;
                let lane = usize::from(p.requests == 0);
                q.lanes[lane].push_front(key);
            }
        }
        return;
    }
    let mut done: Vec<((Kind, u32), bool)> = Vec::new();
    for key in q.flying.clone() {
        let Some(p) = q.pending.get_mut(&key) else { continue };
        if records.loaded(key.0, key.1) {
            done.push((key, true));
        } else if records.refused(key.0, key.1) {
            done.push((key, false));
        } else if p.sent.is_some_and(|t| now - t >= RESEND) {
            p.timeouts += 1;
            if p.timeouts >= TIMEOUTS {
                done.push((key, false));
            } else {
                p.sent = None;
                let lane = usize::from(p.requests == 0);
                q.lanes[lane].push_front(key);
                q.flying.retain(|k| *k != key);
            }
        }
    }
    let settled = now - *q.in_world.get_or_insert(now) >= SETTLE;
    if let Some(commands) = commands.filter(|_| settled && now - q.last >= SPACING) {
        while let Some(key) = q.next() {
            if records.loaded(key.0, key.1) {
                done.push((key, true));
                continue;
            }
            records.send(key.0, key.1, &commands);
            if let Some(p) = q.pending.get_mut(&key) {
                p.sent = Some(now);
            }
            q.flying.push(key);
            q.last = now;
            break;
        }
    }
    if done.is_empty() {
        return;
    }
    let Ok(mut out) = DONE.lock() else { return };
    for (key, ok) in done {
        q.flying.retain(|k| *k != key);
        if let Some(p) = q.pending.remove(&key) {
            out.push(Done {
                kind: key.0,
                id: key.1,
                ok,
                requests: p.requests,
                implicit: p.implicit,
                frames: 0,
            });
        }
    }
}

fn fire(mut vm: crate::script_calls::VmWith<()>) {
    let done = match DONE.lock() {
        Ok(mut d) if !d.is_empty() => std::mem::take(&mut *d),
        _ => return,
    };
    let mut early = Vec::new();
    vm.run(|script| {
        let Some(script) = script else { return };
        for mut d in done {
            if d.ok && d.kind == Kind::Item && !item_held(script, d.id) && d.frames < COPY_FRAMES {
                script.read_item_templates([d.id]);
                d.frames += 1;
                early.push(d);
                continue;
            }
            let args = || vec![V::Int(i64::from(d.id)), V::Bool(d.ok)];
            let requests = if d.kind == Kind::Item { d.requests } else { d.requests.min(1) };
            for _ in 0..requests {
                script.fire_event(d.kind.event(), args());
            }
            if d.implicit && d.kind == Kind::Item {
                script.fire_event("GET_ITEM_INFO_RECEIVED", args());
            }
        }
    });
    if !early.is_empty() {
        if let Ok(mut d) = DONE.lock() {
            d.extend(early);
        }
    }
}

/// What the Lua half reads at the call: the caches and the player's body.
#[derive(SystemParam)]
pub(crate) struct LoadsLive<'w, 's> {
    records: Records<'w>,
    me: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
    displays: Option<Res<'w, crate::entities::Creatures>>,
    map: Option<Res<'w, benilla_world::world_map::CurrentMap>>,
    zone: Option<Res<'w, crate::area::CommittedZone>>,
    group: Option<Res<'w, crate::ui_party::GroupState>>,
    index: Option<Res<'w, crate::net::GuidIndex>>,
    transforms: Query<'w, 's, &'static Transform, With<crate::net::Guid>>,
    player: Option<Res<'w, crate::player::Player>>,
    self_guid: Option<Res<'w, crate::net::SelfGuid>>,
    stores: Query<'w, 's, &'static ObjectStore>,
    items: Option<Res<'w, crate::entities::ItemDisplays>>,
    game_objects: Option<Res<'w, crate::entities::GameObjects>>,
    visuals: Option<Res<'w, crate::creature_anim::SpellVisuals>>,
    spells: Option<Res<'w, crate::ui_action::Spells>>,
}

impl LoadsLive<'_, '_> {
    /// A held unit's world position: the player's own, else its object's.
    fn world_position(&self, guid: u64) -> Option<[f32; 3]> {
        let at = if self.self_guid.as_deref().and_then(|g| g.0) == Some(guid) {
            self.player.as_deref()?.pos
        } else {
            let entity = *self.index.as_deref()?.0.get(&guid)?;
            self.transforms.get(entity).ok()?.translation
        };
        Some(benilla_assets::coords::bevy_to_wow(at))
    }

    pub(crate) fn answer(&self, ask: &mut benilla_ui::script::live::LiveAsk<'_>) -> bool {
        ask.answer(|q: &LoadedNow| Some(self.records.loaded(q.0, q.1)))
            || ask.answer(|q: &CreatureDisplayNow| {
                Some(self.records.names.as_deref()?.creature_record(q.0).map(|r| r.display_id))
            })
            || ask.answer(|q: &benilla_ui::script::octo_mods::classicapi::prof::DisplayKnown| {
                Some(self.displays.as_deref()?.resolves_model(q.0))
            })
            || ask.answer(|_: &MyBodyNow| Some(self.body()))
            || ask.answer(|_: &MapNow| Some(self.map.as_deref().map(|m| m.0)))
            || ask.answer(|q: &UnitZone| {
                Some(match q.0 {
                    None => self.zone.as_deref().and_then(|z| z.0),
                    Some(guid) => self
                        .group
                        .as_deref()
                        .and_then(|g| g.as_of_now().member_record(guid)?.zone)
                        .map(u32::from),
                })
            })
            || ask.answer(|q: &UnitWorld| Some(self.world_position(q.0)))
            || ask.answer(|q: &UnitDisplayNow| {
                Some(self.held(q.0).and_then(|s| Some(s.0.unit_displayid()?.max(0) as u32)))
            })
            || ask.answer(|q: &ObjectNow| {
                Some(self.held(q.0).and_then(|s| {
                    let entry = s.0.object_entry()?;
                    let name = self.records.objects.as_deref().and_then(|o| o.name(entry));
                    Some((name.unwrap_or("").to_string(), entry))
                }))
            })
            || ask.answer(|q: &ItemModelNow| Some(self.item_model(q.0)))
            || ask.answer(|q: &ModelFileNow| Some(self.model_file(&q.0)))
    }

    /// The stored fields of an object the client holds.
    fn held(&self, guid: u64) -> Option<&ObjectStore> {
        self.stores.get(*self.index.as_deref()?.0.get(&guid)?).ok()
    }

    fn model_file(&self, what: &ModelFile) -> Option<(String, f32)> {
        match *what {
            ModelFile::Display(id) => self.displays.as_deref()?.octo_file(id),
            ModelFile::Object(id) => {
                let gos = self.game_objects.as_deref()?;
                Some((gos.octo_file(id)?, 1.0))
            }
            ModelFile::Area(spell) => {
                let visuals = &self.visuals.as_deref()?.0;
                let row = self.spells.as_deref()?.catalog.get(spell)?.visual;
                let stages = visuals.stages(row).filter(|s| s.area_gate != 0)?;
                Some((visuals.effect_path(stages.area_effect)?.to_string(), 1.0))
            }
        }
    }

    fn item_model(&self, item: u32) -> Option<(String, Option<String>)> {
        let info = self.records.items.as_deref()?.template(item, 0, Ask::Read)?;
        let me = self.me.single().ok()?;
        let body = (me.0.unit_race()?, me.0.unit_gender()?);
        self.items.as_deref()?.octo_item_model(info.display_info_id, info.inventory_type, body)
    }

    fn body(&self) -> Option<(u32, u32, bool, u8)> {
        let store = self.me.single().ok()?;
        let display = store.0.unit_displayid().unwrap_or(0).max(0) as u32;
        let native = store.0.unit_native_displayid().unwrap_or(0).max(0) as u32;
        let race = self.displays.as_deref().and_then(|d| d.display_race_sex(display));
        let ours = race.is_none_or(|(race, _)| race == store.race_class().0);
        Some((display, native, ours, store.0.unit_sheath_state().unwrap_or(0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_go_before_the_readers_misses_and_each_id_goes_once() {
        let mut q = Queue::default();
        q.track(Kind::Item, 1, false);
        q.track(Kind::Item, 2, false);
        q.track(Kind::Item, 2, true);
        q.track(Kind::Creature, 1, true);
        q.track(Kind::Creature, 1, true);
        let mut order = Vec::new();
        while let Some(key) = q.next() {
            q.pending.get_mut(&key).unwrap().sent = Some(0.0);
            order.push(key);
        }
        assert_eq!(order, [(Kind::Item, 2), (Kind::Creature, 1), (Kind::Item, 1)]);
        let p = q.pending[&(Kind::Item, 2)];
        assert!(p.implicit && p.requests == 1, "both kinds of waiter are told");
        assert_eq!(q.pending[&(Kind::Creature, 1)].requests, 2);
    }
}
