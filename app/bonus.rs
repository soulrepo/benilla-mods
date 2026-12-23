//! What `GetSpellBonusHealing`, `C_SpellBook.GetPlayerSpellsByAura` and `C_Item.GetStackCount` read
//! off the player: the worn
//! items' enchants, spirit and armor, the set bonuses and the known spells, at the call.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::items::StackCountNow;
use benilla_ui::script::octo_mods::classicapi::spell::KnownSpellsNow;
use benilla_ui::script::octo_mods::classicapi::stats::{Healing, HealingNow, SetBonusesNow, WornItem};

use crate::net::{ObjectStore, Objects, SelfPlayer};

#[derive(SystemParam)]
pub(crate) struct BonusLive<'w, 's> {
    actions: Option<Res<'w, crate::ui_action::PlayerActions>>,
    sets: Option<Res<'w, crate::ui_items::ItemSets>>,
    objects: Objects<'w, 's>,
    me: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
}

impl BonusLive<'_, '_> {
    pub(crate) fn answer(&self, ask: &mut LiveAsk<'_>) -> bool {
        ask.answer(|_: &KnownSpellsNow| Some(self.actions.as_deref()?.spells.iter().copied().collect::<Vec<_>>()))
            || ask.answer(|q: &StackCountNow| {
                let sold = || {
                    let me = &self.me.single().ok()?.0;
                    (0..12).any(|i| me.player_buyback_slot(i) == Some(q.guid)).then_some(())
                };
                if q.sold && sold().is_none() {
                    return Some(0);
                }
                Some(self.objects.store(q.guid).and_then(|s| s.0.item_stack_count()).unwrap_or(0))
            })
            || ask.answer(|_: &HealingNow| self.healing())
            || ask.answer(|q: &SetBonusesNow| {
                Some(self.sets.as_deref()?.0.set(q.0).map(|s| s.bonuses.clone()).unwrap_or_default())
            })
    }

    fn healing(&self) -> Option<Healing> {
        let me = &self.me.single().ok()?.0;
        let worn = (0..19)
            .filter_map(|slot| {
                let item = &self.objects.store(me.player_inv_slot(slot).filter(|&g| g != 0)?)?.0;
                Some(WornItem {
                    entry: item.object_entry()?,
                    property: item.item_random_properties_id(),
                    enchants: [0, 1].map(|s| item.item_enchant(s).unwrap_or(0)),
                })
            })
            .collect();
        Some(Healing {
            worn,
            spirit: me.unit_stat(4).unwrap_or(0) as i32,
            armor: me.unit_resistance(0).unwrap_or(0),
            turtle: super::auras::TURTLE.load(std::sync::atomic::Ordering::Relaxed),
        })
    }
}
