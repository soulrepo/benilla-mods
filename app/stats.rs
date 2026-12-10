//! `SpellItemEnchantment.dbc`'s effects and `ItemRandomProperties.dbc`'s enchants for
//! `C_Item.GetItemStats` (`ui/stats.rs`), read once.

use std::collections::HashMap;

use bevy::prelude::*;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (seat, warm));
}

fn seat(
    assets: Option<Res<benilla_assets::WorldAssets>>,
    props: Option<Res<crate::items::RandomProperties>>,
    mut done: Local<bool>,
) {
    use benilla_assets::LockRecover as _;
    if *done {
        return;
    }
    let (Some(assets), Some(props)) = (assets, props) else { return };
    *done = true;
    let suffixes = props.catalog.iter().map(|(id, p)| (id, p.enchants)).collect();
    let mut enchants = HashMap::new();
    if let Ok(bytes) = assets.chain.lock_recover().read_file("DBFilesClient\\SpellItemEnchantment.dbc") {
        let u = |o: usize| bytes.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if bytes.get(0..4) == Some(b"WDBC") {
            if let (Some(n), Some(fields), Some(size)) = (u(4), u(8), u(12)) {
                let (n, fields, size) = (n as usize, fields as usize, size as usize);
                for r in 0..n {
                    let at = 20 + r * size;
                    let col = |c: usize| if c < fields { u(at + c * 4).unwrap_or(0) } else { 0 };
                    // ID, Effect[3] (1-3), EffectPointsMin[3] (4-6), EffectArg[3] (10-12).
                    let effects = std::array::from_fn(|i| (col(1 + i), col(4 + i) as i32, col(10 + i) as i32));
                    enchants.insert(col(0), effects);
                }
            }
        }
    }
    benilla_ui::script::octo_mods::classicapi::stats::set_tables(enchants, suffixes);
}

/// `Item::Data::WarmCache`: each template a reader asked for that the cache misses goes to the
/// server (`CMSG_ITEM_QUERY_SINGLE`), once while in flight; the landing reaches the VM as any
/// landed record does.
fn warm(items: Option<Res<crate::items::Items>>, commands: Option<Res<crate::net::NetCommands>>) {
    let ids = std::mem::take(&mut *benilla_ui::script::octo_mods::classicapi::items::WARM.lock().unwrap());
    let (Some(items), Some(commands)) = (items, commands) else { return };
    for id in ids {
        let _ = items.template(id, 0, crate::query_cache::Ask::Event(&commands));
    }
}
