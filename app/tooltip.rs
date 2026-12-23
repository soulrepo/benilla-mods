//! nampower's tooltip additions (`tooltip.cpp`): an on-use item spell's cooldown, a known proc's
//! internal cooldown and the proc chance, added to the end of every spell text the client expands
//! (`SpellParserParseTextHook` on `0x5075f0`) while `NP_EnableEnhancedTooltips` is on.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use benilla_formats::{OctoItemSpell, SpellDisplay, TokenPart, OCTO_PARSED_TEXT, OCTO_TOOLTIP_ITEM};

/// `NP_EnableEnhancedTooltips`, 1 unless set.
pub(super) static ENABLED: AtomicBool = AtomicBool::new(true);

/// `gKnownSpellIcdSeconds`.
const KNOWN_ICD_S: &[(u32, u32)] = &[
    (12322, 3),  // Unbridled Wrath
    (18137, 3),  // Shadowguard
    (28780, 1),  // The Eye of the Dead
    (44096, 2),  // Ancient Accord Passive
    (48003, 1),  // Burning Hatred
    (51061, 18), // Uncontained Magic Passive
    (51272, 3),  // Wisdom of the Mak'aru Passive
    (52864, 1),  // Midnight Comet
    (52987, 8),  // Command Whelp Passive
    (52998, 5),  // Decayed Heart Passive
    (58182, 20), // Parasite of Aln Passive
    (58226, 4),  // Nordrassil's Reprieve Passive
];

const ON_EQUIP: u32 = 1;
const CHANCE_ON_HIT: u32 = 2;

pub(super) fn build() {
    if let Ok(mut h) = OCTO_PARSED_TEXT.write() {
        *h = Some(parsed_text);
    }
}

fn parsed_text(spell: &SpellDisplay, parts: &mut Vec<TokenPart>) {
    if ENABLED.load(Relaxed) {
        append(spell.id, spell.proc_chance, &OCTO_TOOLTIP_ITEM.get(), parts);
    }
}

/// `SpellParserParseTextHook`'s three additions, in its order.
fn append(spell: u32, proc_chance: u32, item: &[OctoItemSpell], parts: &mut Vec<TokenPart>) {
    let mut push = |text: String| parts.push(TokenPart::Text(text));
    if let Some(ms) = item_cooldown_ms(item, spell).filter(|ms| *ms != 0) {
        push(if ms >= 60_000 { format!(" CD: {} min", minutes(ms)) } else { format!(" CD: {} sec", (ms + 500) / 1000) });
    }
    if let Some(ms) = KNOWN_ICD_S.iter().find(|(id, _)| *id == spell).map(|(_, s)| s * 1000) {
        push(if ms >= 60_000 { format!(" ICD: {}m", minutes(ms)) } else { format!(" ICD: {}s", (ms + 500) / 1000) });
    }
    // Not when the text already names the number.
    if (1..100).contains(&proc_chance) {
        parts.push(TokenPart::Unless {
            needle: format!("{proc_chance}%"),
            text: format!(" Chance: {proc_chance}%"),
        });
    }
}

/// `%.1f` of `ms / 60000.0f`.
fn minutes(ms: u32) -> String {
    format!("{:.1}", f64::from(ms as f32 / 60_000.0))
}

/// `ItemHasOnUseSpellId`, then `GetTooltipItemCooldownDurationMs`: the longer of the item's own
/// and its category cooldown on the first block that names the spell.
fn item_cooldown_ms(item: &[OctoItemSpell], spell: u32) -> Option<u32> {
    if spell == 0 {
        return None;
    }
    let ms = |v: i32| v.max(0) as u32;
    let mut blocks = item.iter().filter(|s| s.spell_id == spell);
    blocks
        .clone()
        .any(|s| s.trigger != ON_EQUIP && s.trigger != CHANCE_ON_HIT && (s.cooldown_ms > 0 || s.category_cooldown_ms > 0))
        .then(|| blocks.next().map_or(0, |s| ms(s.cooldown_ms).max(ms(s.category_cooldown_ms))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(before: &str, spell: u32, chance: u32, item: &[OctoItemSpell]) -> String {
        let mut parts = vec![TokenPart::Text(before.into())];
        append(spell, chance, item, &mut parts);
        benilla_formats::resolve_parts(&parts, &|_| None, &|t, _| t.into())
    }
    fn block(spell_id: u32, trigger: u32, cooldown_ms: i32, category_cooldown_ms: i32) -> OctoItemSpell {
        OctoItemSpell { spell_id, trigger, cooldown_ms, category_cooldown_ms }
    }

    #[test]
    fn a_proc_chance_shows_unless_the_text_names_it() {
        assert_eq!(text("Hits.", 1, 5, &[]), "Hits. Chance: 5%");
        assert_eq!(text("5% to hit.", 1, 5, &[]), "5% to hit.");
        assert_eq!(text("15% to hit.", 1, 5, &[]), "15% to hit.", "strstr finds it inside 15%");
        assert_eq!(text("Hits.", 1, 0, &[]), "Hits.");
        assert_eq!(text("Hits.", 1, 100, &[]), "Hits.");
        assert_eq!(text("Hits.", 1, 101, &[]), "Hits.");
    }

    #[test]
    fn the_additions_come_as_cooldown_icd_chance() {
        assert_eq!(text("X.", 12322, 40, &[block(12322, 0, 30_000, -1)]), "X. CD: 30 sec ICD: 3s Chance: 40%");
    }

    #[test]
    fn an_on_use_spell_shows_the_longer_cooldown() {
        assert_eq!(text("", 7, 0, &[block(7, 0, 120_000, 20_000)]), " CD: 2.0 min");
        assert_eq!(text("", 7, 0, &[block(7, 0, -1, 90_000)]), " CD: 1.5 min");
        assert_eq!(text("", 7, 0, &[block(7, 0, 1_500, 0)]), " CD: 2 sec");
        assert_eq!(text("", 7, 0, &[block(7, 1, 120_000, 0)]), "", "on equip");
        assert_eq!(text("", 7, 0, &[block(7, 2, 120_000, 0)]), "", "chance on hit");
        assert_eq!(text("", 7, 0, &[block(8, 0, 120_000, 0)]), "", "another spell's");
        assert_eq!(text("", 7, 0, &[block(7, 0, -1, -1)]), "", "the spell's own");
    }
}
