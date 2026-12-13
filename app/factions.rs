//! `Faction.dbc`'s names and descriptions for `GetFactionInfoByID` (`ui/lua/basics3.lua`), read
//! once from the client's data.

use std::collections::HashMap;

use bevy::prelude::*;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, seat);
}

fn seat(assets: Option<Res<benilla_assets::WorldAssets>>, mut done: Local<bool>) {
    use benilla_assets::LockRecover as _;
    if *done {
        return;
    }
    let Some(assets) = assets else { return };
    *done = true;
    let Ok(bytes) = assets.chain.lock_recover().read_file("DBFilesClient\\Faction.dbc") else { return };
    let u = |o: usize| bytes.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if bytes.get(0..4) != Some(b"WDBC") {
        return;
    }
    let (Some(n), Some(fields), Some(size), Some(strings)) = (u(4), u(8), u(12), u(16)) else { return };
    let (n, fields, size, strings) = (n as usize, fields as usize, size as usize, strings as usize);
    let base = 20;
    let Some(strs) = bytes.get(base + n * size..base + n * size + strings) else { return };
    let text = |at: u32| {
        let at = (at as usize).min(strs.len());
        let end = strs[at..].iter().position(|b| *b == 0).map_or(strs.len(), |e| at + e);
        String::from_utf8_lossy(&strs[at..end]).into_owned()
    };
    let mut map = HashMap::new();
    for r in 0..n {
        let at = base + r * size;
        let col = |c: usize| if c < fields { u(at + c * 4).unwrap_or(0) } else { 0 };
        // ID, reputationIndex, 4 race masks, 4 class masks, 4 bases, 4 flags, team, 8 names and
        // their flags, 8 descriptions and theirs.
        map.insert(
            col(0),
            benilla_ui::script::octo_mods::classicapi::player::FactionRecord {
                name: text(col(19)),
                description: text(col(28)),
                parent: col(18),
                rep_index: col(1) as i32,
            },
        );
    }
    benilla_ui::script::octo_mods::classicapi::player::set_factions(map);
}
