//! SuperWoW's app half: the data its Lua functions read that only the app holds.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::superwow::{set_imports_dir, set_raid_marks, set_spells, SpellRow};

pub(crate) fn build(app: &mut App) {
    if let Some(home) = crate::local_state::home() {
        set_imports_dir(home.join("Imports"));
    }
    app.add_systems(Update, (seat_spell_table, publish_raid_marks));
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

/// Keep the `markN` tokens on the group's raid target board.
fn publish_raid_marks(group: Option<Res<crate::ui_party::GroupState>>, mut last: Local<[u64; 8]>) {
    let Some(group) = group else { return };
    if group.raid_targets != *last {
        *last = group.raid_targets;
        set_raid_marks(group.raid_targets);
    }
}
