//! The combat log file's app half: `WoWCombatLog-MMDDYY_HHMMSS.txt` in `benilla-config/Logs`,
//! a new one each time combat logging starts, each line stamped as the chat log stamps its own.

use std::io::Write as _;

use bevy::prelude::*;
use benilla_ui::script::octo_mods::classicapi::combatfile::{LINES, START};

pub(crate) fn build(app: &mut App) {
    app.add_systems(Last, write);
}

/// The UTC year of now (the stamp has the local month and day).
fn year() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    // Howard Hinnant's civil-from-days.
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + i64::from(m <= 2)
}

fn write(mut file: Local<Option<std::fs::File>>) {
    use std::sync::atomic::Ordering::Relaxed;
    if START.swap(false, Relaxed) {
        *file = None;
        let stamp = crate::ui_chat::logging::stamp();
        // "M/D HH:MM:SS.mmm"
        let nums: Vec<u32> = stamp
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|s| s.parse().ok())
            .collect();
        if let (Some(dir), [mo, d, h, mi, s, ..]) = (crate::local_state::logs_dir(), nums.as_slice()) {
            let _ = std::fs::create_dir_all(&dir);
            let name = format!(
                "WoWCombatLog-{mo:02}{d:02}{:02}_{h:02}{mi:02}{s:02}.txt",
                year().rem_euclid(100)
            );
            *file = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(name)).ok();
        }
    }
    let lines = match LINES.lock() {
        Ok(mut l) if !l.is_empty() => std::mem::take(&mut *l),
        _ => return,
    };
    let Some(f) = file.as_mut() else { return };
    let stamp = crate::ui_chat::logging::stamp();
    let mut out = String::new();
    for line in lines {
        out.push_str(&stamp);
        out.push_str("  ");
        out.push_str(&line);
        out.push('\n');
    }
    let _ = f.write_all(out.as_bytes());
}
