//! The app half of profession links (`tradeskill/Link.cpp`): the player's own link, whose link a
//! window shows, and a linker's race and class.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use benilla_ui::script::octo_mods::classicapi::tradelinks::{TradeLinkNow, TradeLinkedNow, TradeLinkerNow};

use crate::net::{ObjectStore, Objects, SelfGuid, SelfPlayer};
use crate::query_cache::Ask;

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(SystemParam)]
pub(crate) struct TradeLinkLive<'w, 's> {
    trade: Option<Res<'w, crate::ui_tradeskill::TradeSkillOpen>>,
    craft: Option<Res<'w, crate::ui_craft::CraftOpen>>,
    actions: Option<Res<'w, crate::ui_action::PlayerActions>>,
    spells: Option<Res<'w, crate::ui_action::Spells>>,
    skill_lines: Option<Res<'w, crate::ui_spellbook::SkillLines>>,
    names: Option<Res<'w, crate::names::NameCache>>,
    me: Option<Res<'w, SelfGuid>>,
    store: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
    objects: Objects<'w, 's>,
}

/// `Build`'s bits: one per row, six to a character, low bit first.
fn encode(bits: impl Iterator<Item = bool>) -> String {
    let (mut out, mut v, mut n) = (String::new(), 0u8, 0);
    for set in bits {
        v |= u8::from(set) << n;
        n += 1;
        if n == 6 {
            out.push(char::from(BASE64[usize::from(v)]));
            (v, n) = (0, 0);
        }
    }
    if n != 0 {
        out.push(char::from(BASE64[usize::from(v)]));
    }
    out
}

/// `MatchRaceClass`: the row's masks take the player, its exclude flags unread.
fn admits(mask: u32, id: u8) -> bool {
    mask == 0 || id.checked_sub(1).is_some_and(|b| mask & 1u32.wrapping_shl(u32::from(b)) != 0)
}

impl TradeLinkLive<'_, '_> {
    pub(crate) fn answer(&self, ask: &mut benilla_ui::script::live::LiveAsk<'_>) -> bool {
        ask.answer(|q: &TradeLinkNow| Some(self.link(q.0)))
            || ask.answer(|q: &TradeLinkedNow| Some(self.linked(q.0)))
            || ask.answer(|q: &TradeLinkerNow| Some(self.linker(q.0)))
    }

    fn shown(&self, craft: bool) -> Option<&crate::ui_tradeskill::OctoShown> {
        if craft {
            self.craft.as_deref().map(|o| &o.octo)
        } else {
            self.trade.as_deref().map(|o| &o.octo)
        }
    }

    /// The player's own link for the profession the window is open on, a link's included.
    fn link(&self, craft: bool) -> Option<String> {
        let open = if craft { self.craft.as_deref()?.line } else { self.trade.as_deref()?.line };
        open?;
        let spell_id = self.shown(craft)?.spell_id;
        let spell = self.spells.as_deref()?.catalog.get(spell_id)?;
        if spell.effects[0] != benilla_formats::SPELL_EFFECT_TRADE_SKILL {
            return None;
        }
        let store = self.store.single().ok()?;
        let (race, class) = store.race_class();
        let lines = &self.skill_lines.as_deref()?.catalog;
        let line = lines.spell_to_line(spell_id, race, class)?;
        lines.line(line)?;
        let rows = lines.octo_line_rows(line);
        if rows.is_empty() {
            return None;
        }
        let known = &self.actions.as_deref()?.spells;
        let (rank, max) = crate::ui_tradeskill::skill_rank(store, line);
        let bits = encode(rows.iter().map(|&(_, spell, races, classes)| {
            known.contains(&spell) && admits(races, race) && admits(classes, class)
        }));
        let guid = self.me.as_deref()?.0?;
        Some(format!(
            "|cffffd000|Htrade:{spell_id}:{rank}:{max}:{guid:X}:{bits}|h[{}]|h|r",
            spell.name
        ))
    }

    fn linked(&self, craft: bool) -> Option<(u64, Option<String>)> {
        let guid = self.shown(craft)?.linked.as_ref()?.guid;
        let name = self
            .names
            .as_deref()
            .and_then(|n| n.resolve_player(guid, Ask::Read))
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        Some((guid, name))
    }

    fn linker(&self, guid: u64) -> Option<(u8, u8)> {
        if self.me.as_deref().and_then(|g| g.0) == Some(guid) {
            return self.store.single().ok().map(ObjectStore::race_class);
        }
        self.names
            .as_deref()
            .and_then(|n| n.player_traits(guid))
            .map(|(race, class, _)| (race, class))
            .or_else(|| self.objects.store(guid).map(ObjectStore::race_class))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_pack_six_rows_to_a_character_low_bit_first() {
        assert_eq!(encode([true, false, false, false, false, false, true].into_iter()), "BB");
        assert_eq!(encode([true; 12].into_iter()), "//");
        assert_eq!(encode([false, false, false, false, true, true].into_iter()), "w");
        assert_eq!(encode(std::iter::empty()), "");
    }

    #[test]
    fn a_rows_masks_take_every_race_and_class_at_zero() {
        assert!(admits(0, 3));
        assert!(admits(1 << 2, 3));
        assert!(!admits(1 << 3, 3));
    }
}
