//! UnitXP_SP3's app half: every unit near the player, with its position, facing, reach and
//! line of sight, published to the UI half each frame.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::unitxp::{with_board_mut, UnitGeo};

/// Units farther than this from the player are left off the board.
const BOARD_RANGE: f32 = 100.0;
/// Line of sight is measured out to this distance, each unit at most this often.
const SIGHT_RANGE: f32 = 60.0;
const SIGHT_EVERY: f32 = 0.2;
/// Chest height above a unit's feet, yards, for the line-of-sight ray's two ends.
const CHEST: f32 = 1.5;

pub(crate) fn build(app: &mut App) {
    app.add_systems(
        Update,
        publish.run_if(resource_exists::<benilla_world::collision::MoverTraceExclusions>),
    )
    .add_systems(Last, fps_cap)
    .add_systems(Update, weather_clear);
}

/// `weatherAlwaysClear`: the UI half's switches into the core's weather filter.
fn weather_clear() {
    use std::sync::atomic::Ordering::Relaxed;
    let bits = benilla_ui::script::octo_mods::unitxp::WEATHER_CLEAR.load(Relaxed);
    crate::net::world::OCTO_WEATHER_CLEAR.store(bits, Relaxed);
}

/// UnitXP's frame caps: the frame sleeps out what is left of `1 / cap` (the background cap while
/// the window has no focus).
fn fps_cap(windows: Query<&Window>, mut last: Local<Option<std::time::Instant>>) {
    use benilla_ui::script::octo_mods::unitxp::{BACKGROUND_FPS_CAP, FPS_CAP};
    use std::sync::atomic::Ordering::Relaxed;
    let focused = windows.iter().any(|w| w.focused);
    let cap = if focused { FPS_CAP.load(Relaxed) } else { BACKGROUND_FPS_CAP.load(Relaxed) };
    let now = std::time::Instant::now();
    if cap > 0 {
        if let Some(prev) = *last {
            let frame = std::time::Duration::from_secs_f64(1.0 / f64::from(cap));
            let spent = now.duration_since(prev);
            if spent < frame {
                std::thread::sleep(frame - spent);
            }
        }
    }
    *last = Some(std::time::Instant::now());
}

#[allow(clippy::type_complexity)]
fn publish(
    me: Query<(&crate::net::Guid, &Transform), With<crate::net::SelfPlayer>>,
    units: Query<(&crate::net::Guid, &Transform, &crate::net::ObjectStore)>,
    camera: Query<&GlobalTransform, With<benilla_world::view::WorldCamera>>,
    collide: benilla_world::collision::WorldCollision,
    time: Res<Time>,
    mut sight: Local<HashMap<u64, (f32, bool)>>,
    mut target_sight: Local<HashMap<(u64, u64), (f32, bool)>>,
    mut fighting: Local<Vec<(u64, Vec3, u64)>>,
    mut last_pos: Local<HashMap<u64, Vec3>>,
) {
    let Ok((me_guid, me_tf)) = me.single() else { return };
    let now = time.elapsed_secs();
    let cam = camera.iter().next();
    let cam_pos = cam.map_or(me_tf.translation, |c| c.translation());
    let cam_fwd = cam.map(|c| c.forward().as_vec3());
    let eye = me_tf.translation + Vec3::Y * CHEST;

    let cam_wow = benilla_assets::coords::bevy_to_wow(cam_pos);
    let board_range_sq = BOARD_RANGE * BOARD_RANGE;
    let sight_range_sq = SIGHT_RANGE * SIGHT_RANGE;

    fighting.clear();
    with_board_mut(|board| {
        board.me = me_guid.0;
        board.camera = cam_wow;
        board.units.clear();
        for (guid, tf, store) in &units {
            if !store.is_unit() {
                continue;
            }
            let d2 = tf.translation.distance_squared(me_tf.translation);
            if d2 > board_range_sq {
                continue;
            }
            let f = tf.forward();
            // A Bevy forward `f` is the WoW heading atan2(-f.x, -f.z).
            let facing = (-f.x).atan2(-f.z).rem_euclid(std::f32::consts::TAU);
            let in_sight = if guid.0 == me_guid.0 {
                Some(true)
            } else if d2 <= sight_range_sq {
                // Stagger expiry per guid so nearby units don't all raycast on the same frame.
                let phase = ((guid.0 & 15) as f32) * (SIGHT_EVERY / 16.0);
                let fresh = sight
                    .get(&guid.0)
                    .filter(|(at, _)| now - at < SIGHT_EVERY + phase)
                    .map(|s| s.1);
                Some(fresh.unwrap_or_else(|| {
                    let chest = tf.translation + Vec3::Y * CHEST;
                    let span = chest - eye;
                    let clear = match Dir3::new(span) {
                        Ok(dir) => !collide
                            .ray_body_blocked(eye, dir, (span.length() - 0.5).max(0.0)),
                        Err(_) => true,
                    };
                    sight.insert(guid.0, (now, clear));
                    clear
                }))
            } else {
                None
            };
            let view_angle = cam_fwd
                .and_then(|fwd| {
                    let to = (tf.translation - cam_pos).normalize_or_zero();
                    (to != Vec3::ZERO).then(|| fwd.dot(to).clamp(-1.0, 1.0).acos())
                })
                .unwrap_or(0.0);
            let target = store.0.unit_target().unwrap_or(0);
            let in_combat = store.0.unit_flags() & 0x0008_0000 != 0;
            let is_player = benilla_protocol::guid::is_player(guid.0);
            if !is_player && in_combat && target != 0 && target != me_guid.0 && d2 <= sight_range_sq {
                fighting.push((guid.0, tf.translation, target));
            }
            board.units.insert(
                guid.0,
                UnitGeo {
                    pos: benilla_assets::coords::bevy_to_wow(tf.translation),
                    facing,
                    combat_reach: store.0.unit_combat_reach(),
                    bounding_radius: store.0.unit_bounding_radius(),
                    is_player,
                    in_sight,
                    // A unit fighting me sees me as I see it; the others are measured below.
                    target_in_sight: (target == me_guid.0).then_some(in_sight).flatten(),
                    view_angle,
                    target,
                    in_combat,
                    moving: last_pos
                        .insert(guid.0, tf.translation)
                        .is_some_and(|p| p.distance_squared(tf.translation) > 1e-4),
                },
            );
        }
        // A fighting creature and its target (not me): whether they see each other, which
        // `behind` asks before it turns the creature to face its target (inSight.cpp). The same
        // chest-high ray as the player's sight, each pair at most every SIGHT_EVERY.
        for &(guid, at, target) in fighting.iter() {
            let Some(t) = board.units.get(&target) else { continue };
            let to = benilla_assets::coords::wow_to_bevy(t.pos);
            let fresh = target_sight
                .get(&(guid, target))
                .filter(|(when, _)| now - when < SIGHT_EVERY)
                .map(|s| s.1);
            let clear = fresh.unwrap_or_else(|| {
                let (from, to) = (at + Vec3::Y * CHEST, to + Vec3::Y * CHEST);
                let span = to - from;
                let clear = match Dir3::new(span) {
                    Ok(dir) => !collide.ray_body_blocked(from, dir, (span.length() - 0.5).max(0.0)),
                    Err(_) => true,
                };
                target_sight.insert((guid, target), (now, clear));
                clear
            });
            if let Some(u) = board.units.get_mut(&guid) {
                u.target_in_sight = Some(clear);
            }
        }
        if target_sight.len() > 512 {
            target_sight.retain(|(g, _), _| board.units.contains_key(g));
        }
        if sight.len() > 512 {
            sight.retain(|g, _| board.units.contains_key(g));
        }
        if last_pos.len() > 512 {
            last_pos.retain(|g, _| board.units.contains_key(g));
        }
    });
}
