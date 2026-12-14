//! UnitXP_SP3's app half: every unit near the player, with its position, facing, reach and
//! line of sight, published to the UI half each frame.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::unitxp::{with_board_mut, UnitGeo};

/// Units farther than this from the player are left off the board.
const BOARD_RANGE: f32 = 100.0;
/// Chest height above a unit's feet, yards, for the line-of-sight ray's two ends.
const CHEST: f32 = 1.5;

/// Whether nothing solid lies between two units standing at `a` and `b` (Bevy space): a ray chest
/// high from one to the other, stopping half a yard short.
fn sight_ray(collide: &benilla_world::collision::WorldCollision, a: Vec3, b: Vec3) -> bool {
    let (from, to) = (a + Vec3::Y * CHEST, b + Vec3::Y * CHEST);
    let span = to - from;
    match Dir3::new(span) {
        Ok(dir) => !collide.ray_body_blocked(from, dir, (span.length() - 0.5).max(0.0)),
        Err(_) => true,
    }
}

/// `inSight` between two units neither of which is the player, measured at the call as the mod
/// does (`UnitXP_inSight`): each pair's answer kept 0.1 s, either way round (its cache TTL).
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct UnitxpLive<'w, 's> {
    index: Option<Res<'w, crate::net::GuidIndex>>,
    transforms: Query<'w, 's, &'static Transform, With<crate::net::Guid>>,
    collide: benilla_world::collision::WorldCollision<'w, 's>,
    time: Res<'w, Time>,
    cache: Local<'s, HashMap<(u64, u64), (f32, bool)>>,
}

const PAIR_SIGHT_TTL: f32 = 0.1;

impl crate::script_calls::live::LiveFamily for UnitxpLive<'_, '_> {
    fn answer(&mut self, ask: &mut benilla_ui::script::live::LiveAsk<'_>) -> bool {
        use benilla_ui::script::octo_mods::unitxp::UnitsInSight;
        ask.answer(|q: &UnitsInSight| {
            if q.0 == q.1 {
                return Some(true);
            }
            let now = self.time.elapsed_secs();
            let key = (q.0.min(q.1), q.0.max(q.1));
            if let Some(&(at, clear)) = self.cache.get(&key) {
                if now - at < PAIR_SIGHT_TTL {
                    return Some(clear);
                }
            }
            let index = self.index.as_deref()?;
            let a = self.transforms.get(*index.0.get(&q.0)?).ok()?.translation;
            let b = self.transforms.get(*index.0.get(&q.1)?).ok()?.translation;
            let clear = sight_ray(&self.collide, a, b);
            if self.cache.len() > 512 {
                self.cache.retain(|_, (at, _)| now - *at < PAIR_SIGHT_TTL);
            }
            self.cache.insert(key, (now, clear));
            Some(clear)
        })
    }
}

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (publish, weather_clear))
        .add_systems(Last, fps_cap);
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

/// Distance the player must move before triggering a full range-boundary rescan of all units.
const RESCAN_MOVE_SQ: f32 = 0.5 * 0.5;

#[derive(Default)]
struct PublishCache {
    entity_to_guid: bevy::ecs::entity::EntityHashMap<u64>,
    moving_prev: Vec<u64>,
    last_scan_pos: Option<Vec3>,
    last_me: u64,
    seeded: bool,
}

#[inline]
fn build_unit_geo(
    me_guid: u64,
    guid: u64,
    tf: &Transform,
    store: &crate::net::ObjectStore,
    moving: bool,
) -> UnitGeo {
    let f = tf.forward();
    // A Bevy forward `f` is the WoW heading atan2(-f.x, -f.z).
    let facing = (-f.x).atan2(-f.z).rem_euclid(std::f32::consts::TAU);
    // Line-of-sight rays and camera view angles are computed lazily on demand.
    let in_sight = (guid == me_guid).then_some(true);
    let target = store.0.unit_target().unwrap_or(0);
    let in_combat = store.0.unit_flags() & 0x0008_0000 != 0;
    let is_player = benilla_protocol::guid::is_player(guid);
    UnitGeo {
        pos: benilla_assets::coords::bevy_to_wow(tf.translation),
        facing,
        combat_reach: store.0.unit_combat_reach(),
        bounding_radius: store.0.unit_bounding_radius(),
        is_player,
        in_sight,
        target_in_sight: None,
        view_angle: 0.0,
        target,
        in_combat,
        moving,
    }
}

#[inline]
fn wow_dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

#[allow(clippy::type_complexity)]
fn publish(
    me: Query<(&crate::net::Guid, &Transform), With<crate::net::SelfPlayer>>,
    units: Query<(Entity, &crate::net::Guid, &Transform, &crate::net::ObjectStore)>,
    changed_units: Query<
        (Entity, &crate::net::Guid, &Transform, &crate::net::ObjectStore),
        Or<(
            Added<crate::net::ObjectStore>,
            Changed<Transform>,
            Changed<crate::net::ObjectStore>,
        )>,
    >,
    mut removed_guids: RemovedComponents<crate::net::Guid>,
    mut removed_stores: RemovedComponents<crate::net::ObjectStore>,
    camera: Query<&GlobalTransform, With<benilla_world::view::WorldCamera>>,
    mut cache: Local<PublishCache>,
) {
    let Ok((me_guid, me_tf)) = me.single() else { return };
    let cam = camera.iter().next();
    let cam_pos = cam.map_or(me_tf.translation, |c| c.translation());
    let cam_fwd = cam.map(|c| benilla_assets::coords::bevy_to_wow(c.forward().as_vec3()));
    let cam_wow = benilla_assets::coords::bevy_to_wow(cam_pos);
    let board_range_sq = BOARD_RANGE * BOARD_RANGE;

    let full_rescan = !cache.seeded
        || cache.last_me != me_guid.0
        || cache
            .last_scan_pos
            .is_none_or(|p| p.distance_squared(me_tf.translation) >= RESCAN_MOVE_SQ);

    with_board_mut(|board| {
        board.me = me_guid.0;
        board.camera = cam_wow;
        board.cam_fwd = cam_fwd;

        if full_rescan {
            let _ = removed_guids.read().last();
            let _ = removed_stores.read().last();
            cache.moving_prev.clear();
            cache.entity_to_guid.clear();
            let mut next_units = HashMap::with_capacity(board.units.len());
            for (entity, guid, tf, store) in &units {
                if !store.is_unit() {
                    continue;
                }
                if tf.translation.distance_squared(me_tf.translation) > board_range_sq {
                    continue;
                }
                let pos = benilla_assets::coords::bevy_to_wow(tf.translation);
                let moving = board
                    .units
                    .get(&guid.0)
                    .is_some_and(|old| wow_dist_sq(old.pos, pos) > 1e-4);
                if moving {
                    cache.moving_prev.push(guid.0);
                }
                let geo = build_unit_geo(me_guid.0, guid.0, tf, store, moving);
                next_units.insert(guid.0, geo);
                cache.entity_to_guid.insert(entity, guid.0);
            }
            board.units = next_units;
            cache.last_scan_pos = Some(me_tf.translation);
            cache.last_me = me_guid.0;
            cache.seeded = true;
            return;
        }

        // Clear `moving` on units that moved last frame; any that move again this frame will
        // re-set it in `changed_units` below.
        for g in cache.moving_prev.drain(..) {
            if let Some(u) = board.units.get_mut(&g) {
                u.moving = false;
            }
        }

        for e in removed_guids.read().chain(removed_stores.read()) {
            if let Some(g) = cache.entity_to_guid.remove(&e) {
                board.units.remove(&g);
            }
        }

        for (entity, guid, tf, store) in &changed_units {
            if !store.is_unit() {
                if let Some(g) = cache.entity_to_guid.remove(&entity) {
                    board.units.remove(&g);
                }
                continue;
            }
            if tf.translation.distance_squared(me_tf.translation) > board_range_sq {
                if let Some(g) = cache.entity_to_guid.remove(&entity) {
                    board.units.remove(&g);
                } else {
                    board.units.remove(&guid.0);
                }
                continue;
            }
            let pos = benilla_assets::coords::bevy_to_wow(tf.translation);
            let moving = board
                .units
                .get(&guid.0)
                .is_some_and(|old| wow_dist_sq(old.pos, pos) > 1e-4);
            if moving {
                cache.moving_prev.push(guid.0);
            }
            let geo = build_unit_geo(me_guid.0, guid.0, tf, store, moving);
            board.units.insert(guid.0, geo);
            cache.entity_to_guid.insert(entity, guid.0);
        }
    });
}
