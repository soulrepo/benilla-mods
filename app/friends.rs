//! What `C_FriendList` reads beside 1.12's own friend getters: each friend's guid and class token,
//! and the character's notes file; and the file of the action slots the server does not hold.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::friends::{FriendsLive, FriendsNow};

/// The character's notes file, kept beside the roster, which some asking systems write.
#[derive(Resource, Default)]
pub(crate) struct NotesPath(Option<std::path::PathBuf>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<NotesPath>().add_systems(PreUpdate, follow_character);
}

fn follow_character(
    roster: Option<Res<crate::glue_session::roster::Roster>>,
    mut path: ResMut<NotesPath>,
    slots: Option<ResMut<crate::ui_action::ActionSlots>>,
) {
    let Some(roster) = roster.filter(|r| r.is_changed()) else { return };
    let who = crate::ui_macro::identity(&roster);
    path.0 = who
        .as_ref()
        .and_then(|(realm, name)| crate::local_state::octo_friend_notes_path(realm, name));
    // The action slots' file with it (action/Extended.cpp).
    if let (Some((realm, name)), Some(mut slots)) = (who, slots) {
        slots.octo_file = crate::local_state::octo_action_slots_path(&realm, &name);
    }
}

#[derive(SystemParam)]
pub(crate) struct FriendNotesLive<'w> {
    social: Option<Res<'w, crate::ui_social::SocialState>>,
    path: Option<Res<'w, NotesPath>>,
    tables: crate::ui_unit::NameTables<'w>,
}

impl FriendNotesLive<'_> {
    pub(crate) fn answer(&self, ask: &mut LiveAsk<'_>) -> bool {
        ask.answer(|_: &FriendsNow| {
            let names = self.tables.get();
            let friends = self.social.as_deref()?.octo_friend_ids().into_iter().map(|(guid, class)| {
                let token = u8::try_from(class).ok().and_then(|c| names.class(c)).map(|(_, token)| token.to_string());
                (guid, token)
            });
            let notes = self.path.as_deref().and_then(|p| p.0.clone());
            Some(FriendsLive { notes, friends: friends.collect() })
        })
    }
}
