//! What `ui/more.rs` asks the app: the realm's and the server's clocks, the player's channel, a
//! held unit's facts, the nearest object of a template, and the creature tables.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_protocol::guid;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::more::{
    ChannelNow, ClocksNow, ClosestNow, CreatureRecordNow, FamiliesNow, LanguageNow, MarksNow, NearbyLootNow,
    SelfNow, SkillLineNow, SpellLineNow, TalentLineNow, TalentRowNow, TypesNow, UnitFacts, UnitFactsNow,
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
    talents: Option<Res<'w, crate::ui_talent::Talents>>,
    languages: Option<Res<'w, crate::ui_unit::LanguagesRes>>,
    group: Option<Res<'w, crate::ui_party::GroupState>>,
    logout: Option<Res<'w, crate::ui_logout::LogoutState>>,
    lines: Option<Res<'w, crate::ui_spellbook::SkillLines>>,
}

/// `UNIT_DYNFLAG_LOOTABLE`.
const LOOTABLE: u32 = 0x1;
/// `0x80b058` and `0x80a1e8`: the melee reach's leeway and floor.
const REACH_LEEWAY: f32 = 4.0 / 3.0;
const REACH_MIN: f32 = 5.0;
/// `PLAYER_SKILL_INFO` slots.
const SKILL_SLOTS: u8 = 127;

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

    pub(crate) fn answer_more(&self, ask: &mut LiveAsk<'_>) -> bool {
        ask.answer(|_: &NearbyLootNow| Some(self.nearby_loot()))
            || ask.answer(|q: &TalentRowNow| Some(self.talent_row(q)))
            || ask.answer(|q: &TalentLineNow| Some(self.is_talent_line(q.0)))
            || ask.answer(|q: &LanguageNow| Some(self.languages.as_deref()?.0.name(q.0).map(str::to_owned)))
            || ask.answer(|_: &MarksNow| Some(self.group.as_deref()?.raid_targets))
            || ask.answer(|_: &SelfNow| {
                let f = &self.me.single().ok()?.0;
                let leaving = self.logout.as_deref().is_some_and(|l| l.pending());
                Some((f.player_self_res_spell().unwrap_or(0), f.player_flags(), leaving))
            })
            || ask.answer(|q: &SkillLineNow| {
                let name = self.lines.as_deref()?.catalog.line(q.0).map(|l| l.name.clone());
                Some((name, self.skill_rank(q.0)))
            })
            || ask.answer(|q: &SpellLineNow| {
                let (race, class) = self.me.single().ok()?.race_class();
                let c = &self.lines.as_deref()?.catalog;
                Some(c.spell_to_line(q.0, race, class).or_else(|| c.first_line(q.0)).unwrap_or(0))
            })
    }

    fn skill_rank(&self, line: u32) -> Option<(u32, u32, u32)> {
        let f = &self.me.single().ok()?.0;
        let s = (0..SKILL_SLOTS).filter_map(|i| f.player_skill(i)).find(|s| u32::from(s.skill_id) == line)?;
        Some((s.value.into(), s.max.into(), s.temp_bonus as u16 as u32))
    }

    fn talent_row(&self, q: &TalentRowNow) -> Option<(u32, Vec<u32>)> {
        let catalog = &self.talents.as_deref()?.catalog;
        let tabs = catalog.tabs_for_class(1, u8::try_from(q.class).ok()?);
        let row = catalog.talents_in_tab(tabs.get(q.tab.checked_sub(1)?)?.id).get(q.index.checked_sub(1)?)?;
        Some((row.id, row.ranks.to_vec()))
    }

    fn is_talent_line(&self, spell: u32) -> bool {
        let Some(talents) = self.talents.as_deref() else { return false };
        let name = |id: u32| self.spells.as_deref().and_then(|s| s.catalog.get(id)).map(|d| d.name.as_str());
        let mine = name(spell).filter(|n| !n.is_empty());
        let later = |rank: u32| {
            let lines = self.lines.as_deref();
            lines.is_some_and(|l| l.catalog.rank_and_later(rank).contains(&spell))
        };
        (1..=11)
            .flat_map(|class| talents.catalog.tabs_for_class(1, class))
            .flat_map(|tab| talents.catalog.talents_in_tab(tab.id))
            .flat_map(|t| t.ranks)
            .filter(|&r| r != 0)
            .any(|r| r == spell || (mine.is_some() && name(r) == mine) || later(r))
    }

    fn nearby_loot(&self) -> Vec<u64> {
        let (Some(me), Ok(store), Some(index)) =
            (self.player.as_deref(), self.me.single(), self.index.as_deref())
        else {
            return Vec::new();
        };
        let reaches = |s: &ObjectStore, at: &Transform| {
            let reach = s.0.unit_combat_reach() + store.0.unit_combat_reach() + REACH_LEEWAY;
            at.translation.distance(me.pos) <= reach.max(REACH_MIN)
        };
        (index.0.iter())
            .filter(|(_, &e)| {
                self.held.get(e).is_ok_and(|(s, at)| {
                    s.is_unit() && s.0.unit_dynamic_flags() & LOOTABLE != 0 && reaches(s, at)
                })
            })
            .map(|(&g, _)| g)
            .collect()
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
            power_slot: f.unit_power_type(),
            max_power: std::array::from_fn(|i| f.unit_max_power(i as u8).unwrap_or(0)),
            lootable: f.unit_dynamic_flags() & LOOTABLE != 0,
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
