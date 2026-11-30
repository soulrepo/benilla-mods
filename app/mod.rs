//! The error log's file: `benilla-config/Logs/lua-errors.log`, a new session marker per launch.

use bevy::prelude::*;

pub(crate) fn build(_app: &mut App) {
    if let Some(home) = crate::local_state::home() {
        let path = home.join("Logs").join("lua-errors.log");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Start each launch with a marker, so a run's errors read apart from the last one's.
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| {
                use std::io::Write as _;
                writeln!(f, "\n==== benilla started ====")
            });
        benilla_ui::script::octo_mods::errorlog::set_log_file(path);
    }
}
