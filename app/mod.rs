//! SuperWoW's app half: the data its Lua functions read that only the app holds.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::superwow::{set_imports_dir, set_spells, SpellRow};

pub(crate) fn build(app: &mut App) {
    if let Some(home) = crate::local_state::home() {
        set_imports_dir(home.join("Imports"));
    }
    app.add_systems(Update, seat_spell_table);
}

/// Hand `SpellInfo` the whole `Spell.dbc` (name, rank, icon) and each spell's `SpellRange.dbc`
/// row, once, as soon as the client's spell catalogs have loaded.
fn seat_spell_table(spells: Option<Res<crate::ui_action::Spells>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(spells) = spells else { return };
    let rows: HashMap<u32, SpellRow> = spells
        .catalog
        .iter()
        .map(|(id, d)| {
            let range = spells.ranges.get(d.range_index).map(|r| (r.min, r.max));
            let row = SpellRow {
                name: d.name.clone(),
                rank: d.rank.clone().unwrap_or_default(),
                icon: d.icon.clone(),
                range,
            };
            (id, row)
        })
        .collect();
    set_spells(rows);
    *done = true;
}
