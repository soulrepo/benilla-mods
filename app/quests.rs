//! The completed-quests request (ClassicAPI's `src/quest/Completed.cpp`): the player command
//! `.queststatuses` in guild chat, language 0, which Turtle-lineage servers (OctoWoW among them)
//! answer with `TWQUEST` addon messages that `ui/lua/quests.lua` reads.

use bevy::prelude::*;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (send, send_bank_stores));
}

fn send(commands: Option<Res<crate::net::NetCommands>>) {
    use benilla_ui::script::octo_mods::classicapi::player::QUEST_QUERY;
    if !QUEST_QUERY.swap(false, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if let Some(commands) = commands {
        let _ = commands.0.send(crate::net::ClientCommand::Chat {
            kind: crate::net::ChatKind::Guild,
            target: None,
            text: ".queststatuses".into(),
            language: Some(0),
        });
    }
}

/// `C_Container.AutoStoreItem`'s bank crossings: `CMSG_AUTOSTORE_BANK_ITEM` at the source's wire
/// position (`Item::Swap::AutoStoreFrom`).
pub(crate) fn send_bank_stores(commands: Option<Res<crate::net::NetCommands>>) {
    let stores = std::mem::take(&mut *benilla_ui::script::octo_mods::classicapi::items::BANK_STORES.lock().unwrap());
    let Some(commands) = commands else { return };
    for (bag, slot) in stores {
        if let Some((bag, slot)) = crate::ui_items::wire_pos(bag, slot) {
            let _ = commands.0.send(crate::net::ClientCommand::AutoStoreBankItem { bag, slot });
        }
    }
}
