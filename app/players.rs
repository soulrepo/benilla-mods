//! Feeds `ui/players.rs`: the players the name cache learns, and the realm their file is of.

use benilla_ui::script::octo_mods::classicapi::players;
use bevy::prelude::*;

use crate::names::{OctoPlayer, OCTO_PLAYER};

pub(super) fn build(app: &mut App) {
    if let Ok(mut heard) = OCTO_PLAYER.write() {
        *heard = Some(|news| match news {
            OctoPlayer::Named(guid, name, traits) => players::named(guid, name, traits),
            OctoPlayer::Gone(guid) => players::gone(guid),
            OctoPlayer::Cleared => players::cleared(),
        });
    }
    app.add_systems(PreUpdate, follow_realm).add_systems(Last, flush);
}

fn follow_realm(roster: Option<Res<crate::glue_session::roster::Roster>>) {
    let Some(roster) = roster.filter(|r| r.is_changed()) else { return };
    let Some((realm, _)) = crate::ui_macro::identity(&roster) else { return };
    if let Some((dir, file)) = crate::local_state::octo_player_names_path(&realm) {
        players::realm(dir, file, &realm);
    }
}

fn flush(mut exit: MessageReader<AppExit>, mut at: Local<f32>, time: Res<Time<Real>>) {
    let leaving = exit.read().count() > 0;
    *at += time.delta_secs();
    if leaving || *at >= 10.0 {
        *at = 0.0;
        players::flush(leaving);
    }
}
