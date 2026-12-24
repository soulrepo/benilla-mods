//! Character cvars, as ClassicAPI's `src/cvar/Character.cpp` keeps them: values that belong to the
//! character, stored as `SET name "value"` lines in its account-data section 1 (the reference's
//! per-character `config-cache.wtf`), never in the config file.
//!
//! - Each interface load registers the section's reader: a settled section applies at once (a
//!   `/reload`), a pending one when the server's sync settles it, and again at every later
//!   settling. Every registered cvar takes its saved value, or its default when the file has
//!   none, so the next character never inherits the last one's.
//! - Every accepted change rewrites the file from the live values, leaving out a value equal to
//!   its default; nothing is written while the section is pending, as upstream's write is dropped
//!   then. The file goes up with benilla's other saved sections.

use bevy::prelude::*;

use benilla_ui::script::octo_mods::classicapi::items::{CHAR_CVARS, CHAR_CVARS_LOADED};

use crate::account_data::{sections, AccountData};

/// Section 1, the character's `config-cache.wtf`.
const SECTION: usize = 1;

#[derive(Resource, Default)]
struct CharCvars {
    owned: bool,
    /// The character the live values were applied for, with the values as last applied or written.
    applied: Option<(sections::Identity, Vec<String>)>,
    /// The reader waits for the section to settle.
    held: bool,
    /// A cvar changed since the live values were last compared with the applied ones.
    stale: bool,
}

pub(crate) fn build(app: &mut App) {
    app.init_resource::<CharCvars>().add_systems(Update, step);
}

/// The value of `name`'s `SET name "value"` line, parsed as the console `set` reads it.
fn saved(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut rest = line.trim_start();
        let (cmd, r) = rest.split_once(char::is_whitespace)?;
        if !cmd.eq_ignore_ascii_case("set") {
            return None;
        }
        rest = r.trim_start();
        let (key, r) = rest.split_once(char::is_whitespace)?;
        if !key.eq_ignore_ascii_case(name) {
            return None;
        }
        let r = r.trim();
        Some(match r.strip_prefix('"') {
            Some(q) => q.split('"').next().unwrap_or("").to_string(),
            None => r.split_whitespace().next().unwrap_or("").to_string(),
        })
    })
}

fn live(cvars: &crate::cvars::Cvars) -> Vec<String> {
    CHAR_CVARS
        .iter()
        .map(|(name, default)| cvars.get(name).unwrap_or(default).to_string())
        .collect()
}

fn apply(cvars: &mut crate::cvars::Cvars, id: &sections::Identity) -> Vec<String> {
    let text = sections::path(SECTION, Some(id))
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    for (name, default) in CHAR_CVARS {
        cvars.learn_addon_row(name, default);
        let value = saved(&text, name).unwrap_or_else(|| default.to_string());
        cvars.set(name, &value);
    }
    live(cvars)
}

fn step(
    state: ResMut<CharCvars>,
    mut cvars: Option<ResMut<crate::cvars::Cvars>>,
    data: Option<Res<AccountData>>,
    roster: Option<Res<crate::glue_session::roster::Roster>>,
) {
    // Not `as_deref_mut`, which marks the table changed for every reader each frame.
    let (Some(cvars), Some(data)) = (cvars.as_mut(), data) else {
        return;
    };
    let state = state.into_inner();
    state.stale |= cvars.is_changed();
    if !state.owned {
        for (name, _) in CHAR_CVARS {
            cvars.own_for_session(name, None);
        }
        state.owned = true;
    }
    let Some(id) = roster.as_deref().and_then(crate::ui_macro::identity) else {
        return;
    };
    // The reader's registration, at each interface load.
    if CHAR_CVARS_LOADED.swap(false, std::sync::atomic::Ordering::Relaxed) {
        if data.register(SECTION) {
            state.held = false;
            state.applied = Some((id.clone(), apply(cvars, &id)));
        } else {
            state.held = true;
            state.applied = None;
        }
    }
    // A settling (the sync, a download) runs the reader again.
    if data.take_owed(SECTION) {
        state.held = false;
        state.applied = Some((id.clone(), apply(cvars, &id)));
    }
    if !state.stale || state.held || data.pending(SECTION) {
        return;
    }
    let Some((for_id, last)) = state.applied.as_mut() else {
        return;
    };
    if *for_id != id {
        return;
    }
    let now = live(cvars);
    state.stale = false;
    if now == *last {
        return;
    }
    let mut file = String::new();
    for ((name, default), value) in CHAR_CVARS.iter().zip(&now) {
        if !value.eq_ignore_ascii_case(default) {
            file.push_str(&format!("SET {name} \"{value}\"\n"));
        }
    }
    if let Some(path) = sections::path(SECTION, Some(&id)) {
        match crate::local_state::write_atomic_bytes(&path, file.as_bytes()) {
            Ok(()) => data.saved(&[SECTION]),
            Err(e) => warn!("classicapi: writing {}: {e}", path.display()),
        }
    }
    *last = now;
}

#[cfg(test)]
mod tests {
    #[test]
    fn set_lines_read_as_the_console_reads_them() {
        let text = "SET bagSlotFlags1 \"4\"\nset BANKBAGSLOTFLAGS2 8\nSET other \"1\"\n";
        assert_eq!(super::saved(text, "bagSlotFlags1").as_deref(), Some("4"));
        assert_eq!(super::saved(text, "bankBagSlotFlags2").as_deref(), Some("8"));
        assert_eq!(super::saved(text, "bagSlotFlags2"), None);
    }
}
