//! What `GetSpellInfo` reads off the caster (ClassicAPI's `ReadSpellInfo`), answered at the
//! call: the engine's own cost, per-second cost, cast time and range helpers, and the icon the
//! spell shows.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use benilla_ui::script::octo_mods::classicapi::spell::{SpellInfoLive, SpellInfoNow};
use benilla_ui::script::octo_mods::classicapi::spellchecks::{ItemSpellUsableNow, SpellHasRangeNow, SpellRadiusNow, SpellUsableNow};

use crate::net::{NetCommands, ObjectStore, Objects, SelfPlayer};
use crate::query_cache::Ask;
use crate::spell::{usable, PlayerSkills, RangeUnits, SpellLevel, SpellModifiers};

/// `SPELL_EFFECT_CREATE_ITEM`.
const SPELL_EFFECT_CREATE_ITEM: u32 = 24;

/// `SpellIcon.dbc` row 1's path, the placeholder icon of the recipes that show the item they make
/// (`Spell::Lookup::HasPlaceholderIcon` tests the row id; no other row has this path).
const TEMP_ICON: &str = "Interface\\Icons\\Temp";

#[derive(SystemParam)]
pub(crate) struct ClassicapiLive<'w, 's> {
    spells: Option<Res<'w, crate::ui_action::Spells>>,
    mods: Option<Res<'w, SpellModifiers>>,
    skill_lines: Option<Res<'w, crate::ui_spellbook::SkillLines>>,
    items: Res<'w, crate::items::Items>,
    commands: Res<'w, NetCommands>,
    icons: Option<Res<'w, crate::entities::ItemDisplays>>,
    objects: Objects<'w, 's>,
    me: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
    ranges: RangeUnits<'w, 's>,
    auras: super::auras::AuraBookLive<'w, 's>,
    usable: super::usable::UsableLive<'w, 's>,
    quest: Option<Res<'w, crate::ui_quest::QuestGiver>>,
    names: Option<Res<'w, crate::names::NameCache>>,
    trade_links: super::tradelinks::TradeLinkLive<'w, 's>,
    loads: super::loads::LoadsLive<'w, 's>,
    bonus: super::bonus::BonusLive<'w, 's>,
    friends: super::friends::FriendNotesLive<'w>,
    more: super::more::MoreLive<'w, 's>,
    late: super::late::LateLive<'w, 's>,
    tail: super::tail::TailLive<'w, 's>,
    last: super::last::LastLive<'w, 's>,
}

impl crate::script_calls::live::LiveFamily for ClassicapiLive<'_, '_> {
    fn answer(&mut self, ask: &mut benilla_ui::script::live::LiveAsk<'_>) -> bool {
        ask.answer(|q: &SpellInfoNow| self.spell_info(q.spell, q.pet))
            || ask.answer(|q: &benilla_ui::script::octo_mods::classicapi::auras::AurasNow| self.auras.answer(q))
            || self.trade_links.answer(ask)
            || self.loads.answer(ask)
            || self.bonus.answer(ask)
            || self.friends.answer(ask)
            || self.more.answer(ask)
            || self.more.answer_more(ask)
            || self.late.answer(ask)
            || self.tail.answer(ask)
            || self.last.answer(ask)
            || ask.answer(|q: &SpellUsableNow| self.usable.answer(q))
            || ask.answer(|q: &ItemSpellUsableNow| Some(self.usable.item(q.0)))
            || ask.answer(|q: &SpellHasRangeNow| self.has_range(q.0))
            || ask.answer(|q: &SpellRadiusNow| self.radius(q.0, q.1))
            || ask.answer(|q: &benilla_ui::script::octo_mods::classicapi::sysinfo::PlayerCachedNow| {
                Some(self.names.as_deref().is_some_and(|n| {
                    n.resolve_player(q.0, Ask::Read).is_some_and(|s| !s.is_empty())
                }))
            })
            || ask.answer(|_: &benilla_ui::script::octo_mods::classicapi::spellchecks::QuestDialogNow| {
                Some(self.quest_dialog())
            })
            || ask.answer(|q: &benilla_ui::script::octo_mods::classicapi::spellchecks::UnitReachNow| {
                Some(self.objects.store(q.0).map(|s| s.0.unit_combat_reach()))
            })
    }
}

impl ClassicapiLive<'_, '_> {
    /// The open questgiver panel's cells (`Quest::Dialog`): nothing with no giver.
    fn quest_dialog(&self) -> Option<benilla_ui::script::octo_mods::classicapi::spellchecks::QuestDialog> {
        use benilla_ui::script::QuestPanel;
        let giver = self.quest.as_deref()?;
        let guid = giver.npc.filter(|&g| g != 0)?;
        let cells = &giver.cells;
        let panel = match cells.state.panel {
            QuestPanel::Greeting => 0,
            QuestPanel::Detail => 1,
            QuestPanel::Progress => 2,
            QuestPanel::Reward => 3,
        };
        if panel != 0 && cells.quest == 0 {
            return None;
        }
        let rows = |l: &[benilla_protocol::messages::QuestRewardItem]| l.iter().map(|r| (r.item_id, r.count)).collect();
        Some(benilla_ui::script::octo_mods::classicapi::spellchecks::QuestDialog {
            giver: guid,
            panel,
            quest: if panel == 0 { 0 } else { cells.quest },
            reward_spell: cells.reward_spell,
            rewards: rows(&cells.rewards),
            choices: rows(&cells.choices),
            required: rows(&cells.required),
        })
    }

    /// `EngineHasRange`: the player caster's min/max with a null target, either off zero. No
    /// caster zeroes both, which reads as rangeless.
    fn has_range(&self, spell: u32) -> Option<bool> {
        let spells = self.spells.as_deref()?;
        let mods = self.mods.as_deref()?;
        let d = spells.catalog.get(spell)?;
        self.me.single().ok()?;
        let targets = benilla_formats::RangeTargets { target: None, attack_target: self.ranges.caster_attack_target() };
        let (min, max) = mods
            .min_max_range(d, spells.ranges.get(d.range_index), self.ranges.caster(), targets)
            .unwrap_or((0.0, 0.0));
        let eps = 2f32.powi(-22);
        Some(!(min.abs() < eps) || !(max.abs() < eps))
    }

    /// `Spell::Mod::Apply(record, SPELLMOD_OP_RADIUS, base)`: the player's radius modifiers.
    fn radius(&self, spell: u32, base: f32) -> Option<f32> {
        let d = self.spells.as_deref()?.catalog.get(spell)?;
        Some(self.mods.as_deref()?.apply_float(d, crate::spell::OP_RADIUS, base))
    }

    fn spell_info(&self, spell: u32, pet: bool) -> Option<SpellInfoLive> {
        let spells = self.spells.as_deref()?;
        let mods = self.mods.as_deref()?;
        let d = spells.catalog.get(spell)?;
        let me = self.me.single().ok();
        let skills = PlayerSkills {
            lines: self.skill_lines.as_deref().map(|l| &l.catalog),
            spells: Some(&spells.catalog),
            items: Some(&self.items),
        };
        // The pet selector reads the player's charm, else its summon (`0x6e31fe`, `0x6e33e8`).
        let pet_store = me
            .and_then(|s| s.0.unit_pet_guid())
            .and_then(|g| self.objects.store(g));
        let (cost, per_second, cast_ms) = if pet {
            let level = || SpellLevel::Known(d.skill_level(crate::spell::pet_skill_value(pet_store.map(|p| &p.0))));
            (
                pet_store.map_or(-1, |p| usable::power_cost_at(d, &p.0, level(), mods)),
                usable::per_second_cost(d, level()),
                spells.cast_time_unclamped_ms(d, pet_store.map(|p| &p.0), level(), mods),
            )
        } else {
            let level = || SpellLevel::Player { me, skills };
            (
                me.map_or(-1, |s| usable::power_cost(d, s, skills, mods)),
                usable::per_second_cost(d, level()),
                spells.cast_time_unclamped_ms(d, me.map(|s| &s.0), level(), mods),
            )
        };
        // 0/0 for a melee row, else the caster's with a null target; no caster zeroes both.
        let row = spells.ranges.get(d.range_index);
        let range = if row.is_some_and(|r| r.is_melee()) {
            (0.0, 0.0)
        } else {
            let caster = if pet {
                me.and_then(|s| s.0.unit_summon())
                    .and_then(|g| self.objects.entity(g))
                    .and_then(|e| self.ranges.unit(e).map(|u| (u, self.ranges.attack_target(e))))
            } else {
                me.map(|_| (self.ranges.caster(), self.ranges.caster_attack_target()))
            };
            caster
                .and_then(|(caster, attack_target)| {
                    let targets = benilla_formats::RangeTargets { target: None, attack_target };
                    mods.min_max_range(d, row, caster, targets)
                })
                .unwrap_or((0.0, 0.0))
        };
        Some(SpellInfoLive { cost, per_second, cast_ms, range, shown_icon: self.shown_icon(d, me) })
    }

    /// `Spell::Lookup::DisplayIconPath`: the main hand's for Attack (`0x4e6870`), the ranged
    /// weapon's for an auto-repeat shot (`0x4e6990`) when it has one, the made item's for a
    /// placeholder-icon spell whose first effect makes one (asked for when not cached), else the
    /// spell's own.
    fn shown_icon(&self, d: &benilla_formats::SpellDisplay, me: Option<&ObjectStore>) -> Option<String> {
        let icons = self.icons.as_deref();
        if d.is_melee_auto_attack() {
            if let (Some(me), Some(spells)) = (me, self.spells.as_deref()) {
                return Some(crate::ui_action::melee_auto_attack_icon(me, &spells.forms, &self.objects, &self.items, icons));
            }
        }
        if d.ranged_icon_substitution() {
            if let Some(icon) = me.and_then(|me| crate::ui_action::ranged_weapon_icon(me, &self.objects, &self.items, icons)) {
                return Some(icon);
            }
        }
        if d.effects[0] == SPELL_EFFECT_CREATE_ITEM
            && d.icon.as_deref().is_some_and(|i| i.eq_ignore_ascii_case(TEMP_ICON))
        {
            let made = d.effect_item_type[0];
            let icon = (made != 0)
                .then(|| self.items.template(made, 0, Ask::New(&self.commands)))
                .flatten()
                .and_then(|t| icons?.catalog.get(t.display_info_id)?.icon.clone());
            if icon.is_some() {
                return icon;
            }
        }
        d.icon.clone()
    }
}
