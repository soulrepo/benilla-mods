//! nampower's app half: the Spell.dbc rows its readers answer from.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::nampower::spell::{set_spells, SpellRec};

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, seat_spell_table);
}

fn seat_spell_table(spells: Option<Res<crate::ui_action::Spells>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(spells) = spells else { return };
    let rows: HashMap<u32, SpellRec> = spells
        .catalog
        .iter()
        .map(|(id, d)| {
            let rec = SpellRec {
                name: d.name.clone(),
                rank: d.rank.clone().unwrap_or_default(),
                school: d.school,
                mechanic: d.mechanic,
                attributes: d.attributes,
                attributes_ex: d.attributes_ex,
                power_type: d.power_type,
                mana_cost: d.mana_cost,
                range_index: d.range_index,
                casting_time_index: d.casting_time_index,
                duration_index: d.duration_index,
                stack_amount: d.stack_amount,
                spell_family: d.spell_family,
                spell_family_flags: d.spell_family_flags,
                recovery_ms: d.recovery_ms,
                category_recovery_ms: d.category_recovery_ms,
            };
            (id, rec)
        })
        .collect();
    set_spells(rows);
    *done = true;
}
