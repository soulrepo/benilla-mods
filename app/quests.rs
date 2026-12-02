//! The completed-quests request (ClassicAPI's `src/quest/Completed.cpp`): the player command
//! `.queststatuses` in guild chat, language 0, which Turtle-lineage servers (OctoWoW among them)
//! answer with `TWQUEST` addon messages that `ui/lua/quests.lua` reads.

use bevy::prelude::*;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, send);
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
