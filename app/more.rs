//! What `ui/more.rs` asks the app: the realm's and the server's clocks, the player's channel, a
//! held unit's facts, the nearest object of a template, and the creature tables.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_protocol::guid;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::more::{
    ChannelNow, ClocksNow, ClosestNow, CreatureRecordNow, FamiliesNow, TypesNow, UnitFacts, UnitFactsNow,
};

use crate::creature_type::CreatureTypeSources;
use crate::names::NameCache;
use crate::net::{GuidIndex, ObjectStore, SelfPlayer, ServerTime, ServerWallClock};

/// Past every id of `CreatureFamily.dbc` and `CreatureType.dbc`.
const TABLE_IDS: std::ops::Range<u32> = 1..256;

#[derive(SystemParam)]
pub(crate) struct MoreLive<'w, 's> {
    realm: Option<Res<'w, ServerTime>>,
    server: Option<Res<'w, ServerWallClock>>,
    me: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
    index: Option<Res<'w, GuidIndex>>,
    held: Query<'w, 's, (&'static ObjectStore, &'static Transform)>,
    player: Option<Res<'w, crate::player::Player>>,
    names: Option<Res<'w, NameCache>>,
    spells: Option<Res<'w, crate::ui_action::Spells>>,
    types: Option<Res<'w, crate::target::CreatureTypes>>,
    pets: Option<Res<'w, crate::ui_pet_stats::PetFamilyTables>>,
}

impl MoreLive<'_, '_> {
    pub(crate) fn answer(&self, ask: &mut LiveAsk<'_>) -> bool {
        ask.answer(|_: &ClocksNow| {
            let realm = self.realm.as_deref().and_then(|t| t.0.octo_epoch());
            let server = self.server.as_deref().and_then(|c| c.now_unix()).map(|n| n as i64);
            Some((realm, server))
        }) || ask.answer(|_: &ChannelNow| Some(self.me.single().map_or(0, |s| s.0.unit_channel_spell())))
            || ask.answer(|q: &UnitFactsNow| Some(self.facts(q.0)))
            || ask.answer(|q: &ClosestNow| Some(self.closest(q)))
            || ask.answer(|q: &CreatureRecordNow| {
                let r = self.names.as_deref()?.creature_record(q.0);
                Some(r.map(|r| {
                    let sub = r.subname.clone().unwrap_or_default();
                    (r.name.clone(), sub, [r.creature_type, r.pet_family, r.rank, r.display_id])
                }))
            })
            || ask.answer(|_: &FamiliesNow| {
                let families = &self.pets.as_deref()?.families;
                let row = |id| {
                    let f = families.get(id).filter(|f| !f.name.is_empty())?;
                    Some((id, f.name.clone(), f.icon.clone()))
                };
                Some(TABLE_IDS.filter_map(row).collect())
            })
            || ask.answer(|_: &TypesNow| {
                let types = &self.types.as_deref()?.0;
                Some(TABLE_IDS.filter_map(|id| Some((id, types.name(id)?.to_string()))).collect())
            })
    }

    fn facts(&self, guid: u64) -> Option<UnitFacts> {
        let entity = *self.index.as_deref()?.0.get(&guid)?;
        let (store, at) = self.held.get(entity).ok()?;
        let f = &store.0;
        let names = self.names.as_deref();
        let creature_type = names.map_or(0, |n| {
            CreatureTypeSources::of_resources(n, self.spells.as_deref(), self.types.as_deref()).of(store)
        });
        let family = (!guid::is_player(guid))
            .then(|| names?.creature_record(f.object_entry()?).map(|r| r.pet_family))
            .flatten()
            .unwrap_or(0);
        let ahead = at.forward();
        Some(UnitFacts {
            owner: f
                .unit_charmed_by()
                .filter(|&g| g != 0)
                .or(f.unit_created_by())
                .unwrap_or(0),
            creature_type,
            family,
            flags: f.unit_flags(),
            facing: (-ahead.x).atan2(-ahead.z).rem_euclid(std::f32::consts::TAU),
        })
    }

    fn closest(&self, q: &ClosestNow) -> Option<(f32, f32, f64)> {
        let me = self.player.as_deref()?.pos;
        let high = if q.object { guid::HIGH_GAMEOBJECT } else { guid::HIGH_UNIT };
        self.index
            .as_deref()?
            .0
            .iter()
            .filter(|(&g, _)| guid::high(g) == high && ((g >> 24) & 0xFF_FFFF) as u32 == q.entry)
            .filter_map(|(_, &e)| Some(self.held.get(e).ok()?.1.translation))
            .map(|at| (at, at.distance_squared(me)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(at, d2)| {
                let [x, y, _] = benilla_assets::coords::bevy_to_wow(at);
                (x, y, f64::from(d2).sqrt())
            })
    }
}
