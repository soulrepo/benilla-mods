//! What `GetSpellBonusHealing`, `C_SpellBook.GetPlayerSpellsByAura` and `C_Item.GetStackCount` read
//! off the player: the worn
//! items' enchants, spirit and armor, the set bonuses and the known spells, at the call.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::items::StackCountNow;
use benilla_ui::script::octo_mods::classicapi::more::{ItemObjectNow, Talk, TalkNow, TalkQuest};
use benilla_ui::script::octo_mods::classicapi::spell::KnownSpellsNow;
use benilla_ui::script::octo_mods::classicapi::stats::{Healing, HealingNow, SetBonusesNow, WornItem};

use crate::net::{ObjectStore, Objects, SelfPlayer};

#[derive(SystemParam)]
pub(crate) struct BonusLive<'w, 's> {
    actions: Option<Res<'w, crate::ui_action::PlayerActions>>,
    sets: Option<Res<'w, crate::ui_items::ItemSets>>,
    objects: Objects<'w, 's>,
    log: Option<Res<'w, crate::ui_quest_log::QuestLog>>,
    gossip: Option<Res<'w, crate::ui_gossip::GossipState>>,
    giver: Option<Res<'w, crate::ui_quest::QuestGiver>>,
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
            || ask.answer(|q: &ItemObjectNow| {
                let item = &self.objects.store(q.0)?.0;
                let left = self.objects.countdowns(q.0).and_then(|c| c.enchant_deadline_ms(1));
                Some((
                    item.item_flags().unwrap_or(0),
                    item.item_enchant(1).unwrap_or(0) as u32,
                    left,
                    item.item_enchant_charges(1),
                ))
            })
            || ask.answer(|_: &TalkNow| Some(self.talk()))
            || ask.answer(|_: &HealingNow| self.healing())
            || ask.answer(|q: &SetBonusesNow| {
                Some(self.sets.as_deref()?.0.set(q.0).map(|s| s.bonuses.clone()).unwrap_or_default())
            })
    }

    fn talk(&self) -> Talk {
        let info = |id: u32| {
            self.log.as_deref().and_then(|l| l.template_store().get(id)).map_or(0, |t| t.quest_type)
        };
        if let Some(s) = self.gossip.as_deref().filter(|s| s.npc.is_some() && s.greeting.is_some()) {
            return Talk {
                kind: 1,
                text: s.text.clone(),
                quests: (s.quests.iter())
                    .map(|(id, icon, level, title)| TalkQuest {
                        id: *id,
                        info: info(*id),
                        title: title.clone(),
                        level: *level,
                        active: matches!(icon, 3 | 4),
                        complete: *icon == 4,
                    })
                    .collect(),
                options: (s.options.iter())
                    .filter(|o| (o.index as i32) >= 0)
                    .map(|o| (o.index, o.icon, o.message.clone()))
                    .collect(),
            };
        }
        let greeting = |g: &&crate::ui_quest::QuestGiver| {
            g.npc.is_some() && matches!(g.view, Some(crate::ui_quest::QuestView::Greeting(_)))
        };
        let Some(g) = self.giver.as_deref().filter(greeting) else { return Talk::default() };
        let Some(crate::ui_quest::QuestView::Greeting(list)) = &g.view else { return Talk::default() };
        let quests = list.quests.iter().map(|q| TalkQuest {
            id: q.quest_id,
            info: info(q.quest_id),
            title: q.title.clone(),
            level: q.level,
            active: matches!(q.icon, 3 | 4),
            complete: q.icon == 4,
        });
        Talk { kind: 2, text: g.cells.state.greeting.clone(), quests: quests.collect(), options: Vec::new() }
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
