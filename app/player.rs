//! The app half of `ui/player.rs`: the player's movement flags, form, outdoors and every nearby
//! unit's speeds each frame; the left/right modifier keys; `CopyToClipboard`'s text.

use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;

use bevy::prelude::*;
use benilla_ui::script::octo_mods::classicapi::player::{
    CLIPBOARD, CRIT, EQUIPPED, FORM, KEYS, MOUSE, MOUNTED, MOVE_FLAGS, OUTDOORS, SPEEDS, STEALTHED,
};

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (publish, keys, clipboard));
}

/// Units this near have their speeds published.
const SPEED_RANGE: f32 = 100.0;

fn publish(
    player: Option<Res<crate::player::Player>>,
    outdoors: Option<Res<crate::player::PlayerOutdoors>>,
    me: Query<(&Transform, Ref<crate::net::ObjectStore>), With<crate::net::SelfPlayer>>,
    units: Query<(
        &crate::net::Guid,
        &Transform,
        &crate::net::UnitSpeeds,
        Option<&crate::net::motion::RemoteMotion>,
        Has<crate::net::SelfPlayer>,
    )>,
    time: Res<Time>,
    mut last: Local<HashMap<u64, Vec3>>,
) {
    let flags = player.as_deref().map_or(0, |p| p.move_flags());
    MOVE_FLAGS.store(flags, Relaxed);
    OUTDOORS.store(outdoors.as_deref().is_none_or(|o| o.0), Relaxed);
    let Ok((me_tf, me_store)) = me.single() else { return };
    if me_store.is_changed() {
        FORM.store(me_store.0.unit_shapeshift_form(), Relaxed);
        if let Ok(mut c) = CRIT.lock() {
            let ranged = me_store.0.raw_fields().find(|(i, _)| *i == 1110).map_or(0.0, |(_, v)| f32::from_bits(v));
            *c = (me_store.0.player_crit_percentage().unwrap_or(0.0), ranged);
        }
        if let Ok(mut e) = EQUIPPED.lock() {
            for (i, g) in e.iter_mut().enumerate() {
                *g = me_store.0.player_inv_slot(i as u8).unwrap_or(0);
            }
        }
        STEALTHED.store(me_store.0.unit_is_stealthed(), Relaxed);
        MOUNTED.store(me_store.0.unit_mount_display_id() as i32 > 0, Relaxed);
    }
    let dt = time.delta_secs().max(1e-4);
    let speed_range_sq = SPEED_RANGE * SPEED_RANGE;
    if let Ok(mut guard) = SPEEDS.lock() {
        let map = guard.get_or_insert_with(HashMap::new);
        map.clear();
        for (guid, tf, speeds, remote, is_me) in &units {
            if tf.translation.distance_squared(me_tf.translation) > speed_range_sq {
                continue;
            }
            let s = &speeds.0;
            let moved = last.insert(guid.0, tf.translation).map(|p| p.distance(tf.translation) / dt);
            // Ours and another player's from their move flags; a creature's spline from its motion.
            let current = if is_me {
                crate::net::current_speed(s, flags)
            } else if let Some(r) = remote {
                crate::net::current_speed(s, r.flags)
            } else if moved.is_some_and(|v| v > 0.1) {
                moved.unwrap_or(0.0)
            } else {
                0.0
            };
            map.insert(guid.0, [current, s.run, s.swim]);
        }
        if last.len() > 2048 {
            last.retain(|g, _| map.contains_key(g));
        }
    }
}

fn keys(input: Option<Res<ButtonInput<KeyCode>>>, mouse: Option<Res<ButtonInput<MouseButton>>>) {
    if let Some(mouse) = mouse {
        let mut m = 0u8;
        for (b, bit) in [
            (MouseButton::Left, 1),
            (MouseButton::Right, 2),
            (MouseButton::Middle, 4),
            (MouseButton::Back, 8),
            (MouseButton::Forward, 16),
        ] {
            if mouse.pressed(b) {
                m |= bit;
            }
        }
        MOUSE.store(m, Relaxed);
    }
    let Some(input) = input else { return };
    let mut bits = 0u8;
    for (key, bit) in [
        (KeyCode::ShiftLeft, 1),
        (KeyCode::ShiftRight, 2),
        (KeyCode::ControlLeft, 4),
        (KeyCode::ControlRight, 8),
        (KeyCode::AltLeft, 16),
        (KeyCode::AltRight, 32),
    ] {
        if input.pressed(key) {
            bits |= bit;
        }
    }
    KEYS.store(bits, Relaxed);
}

fn clipboard(
    windows: Query<Option<&bevy::window::RawHandleWrapper>, With<Window>>,
    host: Option<NonSendMut<crate::textinput::HostClipboard>>,
) {
    let Some(text) = CLIPBOARD.lock().ok().and_then(|mut c| c.take()) else { return };
    let Some(mut host) = host else { return };
    let raw = windows.iter().next().flatten();
    host.write(crate::textinput::wayland_display(raw), &text);
}
