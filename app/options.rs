//! The AddOn Options settings ClassicAPI implements natively, read off the CVar table each frame
//! it changes.
//!
//! - Combat: `autoStand`, `autoDismount`, `autoUnshift` (the validator's auto bits,
//!   `crate::spell::validator::OCTO_AUTO_PREPARE`) and `stopAutoAttackOnTargetChange`.
//! - Interface: the nameplate kinds and alphas (`crate::vplates::OCTO_PLATE_FILTER`).
//! - Graphics: `useMaxFPS`/`maxFPS` and `useMaxFPSBk`/`maxFPSBk`, the frame caps.

use bevy::prelude::*;

use crate::spell::validator::{
    OCTO_AUTO_DISMOUNT, OCTO_AUTO_PREPARE, OCTO_AUTO_STAND, OCTO_AUTO_UNSHIFT,
};

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (mirror_cvars, stop_attack_on_target_change))
        .add_systems(Last, fps_cap);
}

/// The frame caps: the frame sleeps out what is left of `1 / cap`, the background cap while the
/// window has no focus.
fn fps_cap(
    cvars: Option<Res<crate::cvars::Cvars>>,
    windows: Query<&Window>,
    mut last: Local<Option<std::time::Instant>>,
) {
    let Some(cvars) = cvars else { return };
    let focused = windows.iter().any(|w| w.focused);
    let (use_cvar, cap_cvar) = if focused { ("useMaxFPS", "maxFPS") } else { ("useMaxFPSBk", "maxFPSBk") };
    let cap = if on(&cvars, use_cvar) {
        cvars.get(cap_cvar).map(crate::cvars::record_float).unwrap_or(0.0)
    } else {
        0.0
    };
    if cap >= 1.0 {
        if let Some(prev) = *last {
            let frame = std::time::Duration::from_secs_f64(1.0 / f64::from(cap));
            let spent = prev.elapsed();
            if spent < frame {
                std::thread::sleep(frame - spent);
            }
        }
    }
    *last = Some(std::time::Instant::now());
}

fn on(cvars: &crate::cvars::Cvars, name: &str) -> bool {
    cvars.flag(name).unwrap_or(false)
}

fn mirror_cvars(cvars: Option<Res<crate::cvars::Cvars>>) {
    let Some(cvars) = cvars else { return };
    if !cvars.is_changed() {
        return;
    }
    let mut bits = 0;
    for (name, bit) in [
        ("autoStand", OCTO_AUTO_STAND),
        ("autoDismount", OCTO_AUTO_DISMOUNT),
        ("autoUnshift", OCTO_AUTO_UNSHIFT),
    ] {
        if on(&cvars, name) {
            bits |= bit;
        }
    }
    OCTO_AUTO_PREPARE.store(bits, std::sync::atomic::Ordering::Relaxed);

    let flag = |name: &str, stock: bool| cvars.flag(name).unwrap_or(stock);
    let alpha = |name: &str| cvars.get(name).and_then(|v| v.trim().parse::<f32>().ok());
    let stock = crate::vplates::OctoPlateFilter::STOCK;
    let filter = crate::vplates::OctoPlateFilter {
        enemy_minions: flag("nameplateShowEnemyMinions", stock.enemy_minions),
        enemy_pets: flag("nameplateShowEnemyPets", stock.enemy_pets),
        enemy_guardians: flag("nameplateShowEnemyGuardians", stock.enemy_guardians),
        enemy_totems: flag("nameplateShowEnemyTotems", stock.enemy_totems),
        friendly_players: flag("nameplateShowFriendlyPlayers", stock.friendly_players),
        friendly_minions: flag("nameplateShowFriendlyPlayerMinions", stock.friendly_minions),
        friendly_pets: flag("nameplateShowFriendlyPlayerPets", stock.friendly_pets),
        friendly_guardians: flag("nameplateShowFriendlyPlayerGuardians", stock.friendly_guardians),
        friendly_totems: flag("nameplateShowFriendlyPlayerTotems", stock.friendly_totems),
        friendly_npcs: flag("nameplateShowFriendlyNpcs", stock.friendly_npcs),
        selected_alpha: alpha("nameplateSelectedAlpha"),
        not_selected_alpha: alpha("nameplateNotSelectedAlpha"),
    };
    if let Ok(mut f) = crate::vplates::OCTO_PLATE_FILTER.write() {
        *f = filter;
    }
}

/// `stopAutoAttackOnTargetChange`: a new selection while swinging at another unit stops the swing
/// (`CMSG_ATTACKSTOP`), where 1.12 would carry it over.
fn stop_attack_on_target_change(
    cvars: Option<Res<crate::cvars::Cvars>>,
    selection: Option<Res<crate::target::Selection>>,
    me: Query<Entity, With<crate::net::SelfPlayer>>,
    edits: Option<Res<crate::creature_anim::UnitEdits>>,
    word: Option<ResMut<crate::creature_anim::AttackStopInFlight>>,
    commands: Option<Res<crate::net::NetCommands>>,
    mut last: Local<Option<u64>>,
) {
    let (Some(cvars), Some(selection)) = (cvars, selection) else { return };
    let now = selection.guid;
    if *last == now {
        return;
    }
    *last = now;
    if !on(&cvars, "stopAutoAttackOnTargetChange") {
        return;
    }
    let (Ok(me), Some(edits), Some(mut word), Some(commands)) = (me.single(), edits, word, commands)
    else {
        return;
    };
    match edits.attack_target(me) {
        Some(t) if Some(t) != now && !word.of(me) => {
            let _ = commands.0.send(crate::net::ClientCommand::AttackStop);
            word.set(me);
        }
        _ => {}
    }
}
