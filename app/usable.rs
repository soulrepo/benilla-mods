//! `IsUsableSpell` / `C_Spell.IsSpellUsable` at the call (ClassicAPI's `spell/Usable.cpp`): the
//! engine's own usability walk on a player spell, the pet bar's power test on a pet spell.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use benilla_ui::script::octo_mods::classicapi::spellchecks::SpellUsableNow;

use crate::items::Items;
use crate::spell::{usable, Cooldowns};
use crate::target::Selection;
use crate::ui_action::{PlayerActions, Spells};

#[derive(SystemParam)]
pub(crate) struct UsableLive<'w, 's> {
    actions: Option<Res<'w, PlayerActions>>,
    spells: Option<Res<'w, Spells>>,
    objects: crate::net::Objects<'w, 's>,
    stores: crate::ui_unit::views::ViewStores<'w, 's>,
    cooldowns: Option<Res<'w, Cooldowns>>,
    selection: Option<Res<'w, Selection>>,
    relations: crate::target::RelationWorld<'w, 's>,
    items: Option<Res<'w, Items>>,
    spell_mods: Option<Res<'w, crate::spell::SpellModifiers>>,
    own_control: Option<Res<'w, crate::player::OwnControlLost>>,
    skill_lines: Option<Res<'w, crate::ui_spellbook::SkillLines>>,
    sub_classes: Option<Res<'w, crate::ui_items::ItemSubClasses>>,
    pet_bar: Option<Res<'w, crate::ui_pet::PetBar>>,
    pet_unit: crate::ui_pet::PetUnit<'w, 's>,
}

impl UsableLive<'_, '_> {
    /// `Compute(spellID, bookType)`: the pet path for a pet-book ask; else the player path when
    /// the player knows the spell, the pet path when only the pet's book holds it.
    pub(crate) fn answer(&self, q: &SpellUsableNow) -> Option<(bool, bool)> {
        let known = self.actions.as_deref()?.spells.contains(&q.spell);
        Some(if q.pet_book {
            self.pet(q.spell)
        } else if known {
            self.player(q.spell)
        } else if q.in_pet_book {
            self.pet(q.spell)
        } else {
            (false, false)
        })
    }

    /// `ComputeUsability` past its item tests.
    pub(crate) fn item(&self, spell: u32) -> (bool, bool) {
        if spell != 0 {
            return self.player(spell);
        }
        (!self.own_control.as_deref().is_some_and(|c| c.0), false)
    }

    /// The spell branch of the bar's recompute: the usability walk on the record.
    fn player(&self, spell: u32) -> (bool, bool) {
        let (Some(spells), Some(cooldowns), Some(items), Some(spell_mods)) = (
            self.spells.as_deref(),
            self.cooldowns.as_deref(),
            self.items.as_deref(),
            self.spell_mods.as_deref(),
        ) else {
            return (false, false);
        };
        let Some(d) = spells.catalog.get(spell) else { return (false, false) };
        let me = self.objects.player();
        let Some(store) = me.and_then(|e| self.stores.get(e).ok()) else { return (false, false) };
        let target = self.selection.as_deref().and_then(|s| s.guid);
        let target_store = target
            .and_then(|g| self.objects.entity(g))
            .filter(|&e| Some(e) != me)
            .and_then(|e| self.stores.get(e).ok());
        let stacks = crate::ui_items::stack_counts(&store.0, &self.stores.item_objects(&self.objects));
        let ctx = usable::UsableCtx {
            store,
            target: target.zip(target_store),
            rel: self.relations.get(),
            cooldowns,
            stacks: &stacks,
            spell_mods,
            control_lost: self.own_control.as_deref().is_some_and(|c| c.0),
            skill_lines: self.skill_lines.as_deref().map(|s| &s.catalog),
            sub_classes: self.sub_classes.as_deref().map(|s| &s.0),
        };
        usable::spell_usable(spell, d, spells, &ctx, &self.objects, items)
    }

    /// The pet branch: the pet can act, then its power of the spell's type (-2 health) against
    /// the cost the player caster's helper gives, a signed compare.
    fn pet(&self, spell: u32) -> (bool, bool) {
        let (Some(spells), Some(bar), Some(spell_mods)) =
            (self.spells.as_deref(), self.pet_bar.as_deref(), self.spell_mods.as_deref())
        else {
            return (false, false);
        };
        let Some(d) = spells.catalog.get(spell) else { return (false, false) };
        let Some(pet) = self.pet_unit.usable_pet(bar) else { return (false, false) };
        let power = match d.power_type as i32 {
            -2 => pet.0.unit_health().unwrap_or(0) as i64,
            t @ 0..=4 => pet.0.unit_power(t as u8).unwrap_or(0) as i64,
            _ => return (false, false),
        };
        let me = self.objects.player().and_then(|e| self.stores.get(e).ok());
        let skills = crate::spell::PlayerSkills {
            lines: self.skill_lines.as_deref().map(|l| &l.catalog),
            spells: Some(&spells.catalog),
            items: self.items.as_deref(),
        };
        let cost = me.map_or(-1, |s| usable::power_cost(d, s, skills, spell_mods)) as i64;
        if cost <= power { (true, false) } else { (false, true) }
    }
}
