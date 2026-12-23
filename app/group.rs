//! `Group::Membership::ResetOnLogout`: the first roster signal after the next login joins again.
//! No event goes out.

use bevy::prelude::*;

pub(super) fn build(app: &mut App) {
    app.add_systems(OnExit(crate::client_state::ClientState::InWorld), || {
        benilla_ui::script::octo_mods::classicapi::group::IN_GROUP.store(false, std::sync::atomic::Ordering::Relaxed);
    });
}
