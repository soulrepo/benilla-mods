//! ClassicAPI's app half: the data its Lua functions read that only the app holds.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::classicapi::spell::{set_spells, SpellRow};

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, seat_spell_table);
}

/// Hand `GetSpellInfo` the client's Spell.dbc, once, when the spell catalogs have loaded.
fn seat_spell_table(spells: Option<Res<crate::ui_action::Spells>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(spells) = spells else { return };
    let rows: HashMap<u32, SpellRow> = spells
        .catalog
        .iter()
        .map(|(id, d)| {
            let row = SpellRow {
                name: d.name.clone(),
                rank: d.rank.clone().unwrap_or_default(),
                icon: d.icon.clone(),
                cast_ms: spells.cast_times.get(d.casting_time_index).map(|c| c.base_ms.max(0)),
                range: spells.ranges.get(d.range_index).map(|r| (r.min, r.max)),
            };
            (id, row)
        })
        .collect();
    set_spells(rows);
    *done = true;
}
