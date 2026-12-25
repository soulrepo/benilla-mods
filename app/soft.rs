//! ClassicAPI's soft targets (`src/target/SoftInteract.cpp`, `SoftUnit.cpp`, `SoftCast.cpp`),
//! picked each frame from the camera's forward:
//!
//! - the soft interact (the Interact Key): with `SoftTargetInteract` on (2 keyboard and mouse,
//!   3 always), the NPC, corpse or object the cursor over it would show an interact mode for
//!   (the world cursor's own classifier), within `SoftTargetInteractRange` (or nearer, usable
//!   right now, unless `SoftTargetInteractRangeIsHard`) and `SoftTargetInteractArc`;
//! - the soft enemy and soft friend (Action Targeting): with `SoftTargetEnemy` /
//!   `SoftTargetFriend` on, a living unit the cursor shows the attack sword over, or a friendly
//!   player (or player's pet), within the side's range and arc. With a target and
//!   `SoftTargetWithLocked` 0, neither is picked. A spell pressed on a bar goes to the soft unit
//!   of its side when the target is not a unit of that side (the core's `OCTO_SOFT`), and with
//!   `TargetAutoEnemy` / `TargetAutoFriend` that unit becomes the target.
//!
//! Arcs: 0 dead ahead, 1 the front cone, 2 anywhere on screen. The Interact Key's bindings
//! interact with the soft interact as a right-click would.

use std::sync::atomic::Ordering::Relaxed;

use bevy::prelude::*;
use benilla_protocol::EntityKind;
use benilla_ui::script::octo_mods::classicapi::soft::{
    SoftIcon, INTERACT_GUID, INTERACT_REQUEST, SOFT_ENEMY, SOFT_FRIEND, SOFT_ICONS, SOFT_INTERACT,
};

use crate::spell::cast_target::{OctoSoft, OCTO_SOFT, OCTO_SOFT_SELECT};
use crate::target::cursor_mode::{classify, CursorInputs, CursorKind};
use crate::target::{Hovered, HoveredObject, Interact, Selection};

/// Interact candidates are looked for out to this far, yards.
const LOOK: f32 = 20.0;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (pick, act).chain())
        .add_systems(Update, notify.after(act));
}

/// This frame's soft targets.
#[derive(Resource, Default)]
pub(crate) struct SoftTargets {
    interact: Option<(Entity, u64)>,
    enemy: Option<(Entity, u64)>,
    friend: Option<(Entity, u64)>,
}

fn cvar_num(cvars: &crate::cvars::Cvars, name: &str, default: f32) -> f32 {
    cvars.get(name).map(crate::cvars::record_float).unwrap_or(default)
}

/// The largest angle off the camera's forward each arc admits.
fn max_angle(arc: i32) -> f32 {
    match arc {
        0 => 20f32.to_radians(),
        1 => 50f32.to_radians(),
        _ => 75f32.to_radians(),
    }
}

/// One side's settings: on, range, arc.
#[derive(Clone, Copy)]
struct Side {
    on: bool,
    range: f32,
    arc: f32,
}

impl Side {
    fn read(cvars: &crate::cvars::Cvars, mode_k: &str, range_k: &str, arc_k: &str, range: f32, arc: f32) -> Self {
        let mode = cvar_num(cvars, mode_k, 0.0) as i32;
        let range = cvar_num(cvars, range_k, range).max(0.0);
        Side {
            on: mode >= 2 && range > 0.0,
            range,
            arc: max_angle(cvar_num(cvars, arc_k, arc) as i32),
        }
    }
}

#[derive(Clone, Copy)]
struct SoftCfg {
    interact_on: bool,
    interact_range: f32,
    interact_hard: bool,
    interact_arc: f32,
    with_locked: i32,
    enemy: Side,
    friend: Side,
}

impl SoftCfg {
    fn read(cvars: &crate::cvars::Cvars) -> Self {
        let interact_mode = cvar_num(cvars, "SoftTargetInteract", 0.0) as i32;
        Self {
            interact_on: interact_mode >= 2,
            interact_range: cvar_num(cvars, "SoftTargetInteractRange", 10.0).max(0.0),
            interact_hard: cvars.flag("SoftTargetInteractRangeIsHard").unwrap_or(false),
            interact_arc: max_angle(cvar_num(cvars, "SoftTargetInteractArc", 0.0) as i32),
            with_locked: cvar_num(cvars, "SoftTargetWithLocked", 1.0) as i32,
            enemy: Side::read(cvars, "SoftTargetEnemy", "SoftTargetEnemyRange", "SoftTargetEnemyArc", 45.0, 2.0),
            friend: Side::read(cvars, "SoftTargetFriend", "SoftTargetFriendRange", "SoftTargetFriendArc", 45.0, 2.0),
        }
    }
}

#[derive(Default)]
struct Best(Option<(f32, Entity, u64)>);

impl Best {
    fn offer(&mut self, score: f32, entity: Entity, guid: u64, held: Option<Entity>) {
        // The one held keeps a small edge, so two near-equal units do not flicker.
        let score = if held == Some(entity) { score - 1.0 } else { score };
        if self.0.is_none_or(|(s, _, _)| score < s) {
            self.0 = Some((score, entity, guid));
        }
    }
    fn get(&self) -> Option<(Entity, u64)> {
        self.0.map(|b| (b.1, b.2))
    }
}

pub(super) fn classify_one(
    inputs: &CursorInputs,
    entity: Entity,
    guid: u64,
    kind: EntityKind,
) -> crate::target::cursor_mode::WorldCursor {
    let mut hovered = Hovered::default();
    let mut object = HoveredObject::default();
    match kind {
        EntityKind::Unit | EntityKind::Player => {
            (hovered.target, hovered.guid) = (Some(entity), Some(guid));
        }
        EntityKind::Corpse => {
            (hovered.corpse, hovered.corpse_guid) = (Some(entity), Some(guid));
        }
        _ => (object.target, object.guid) = (Some(entity), Some(guid)),
    }
    classify(inputs, &hovered, &object).0
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn pick(
    cvars: Option<Res<crate::cvars::Cvars>>,
    me: Query<&Transform, With<crate::net::SelfPlayer>>,
    camera: Query<(&Camera, &GlobalTransform), With<benilla_world::view::WorldCamera>>,
    objects: Query<
        (Entity, &crate::net::Guid, &crate::net::NetEntity, &Transform, Option<&crate::net::ObjectStore>),
        Without<crate::net::SelfPlayer>,
    >,
    selection: Res<Selection>,
    inputs: CursorInputs,
    mut soft: ResMut<SoftTargets>,
    mut cfg_cache: Local<Option<SoftCfg>>,
) {
    let clear = |soft: &mut SoftTargets| {
        if soft.interact.is_some() || soft.enemy.is_some() || soft.friend.is_some() {
            *soft = SoftTargets::default();
            SOFT_INTERACT.store(0, Relaxed);
            SOFT_ENEMY.store(0, Relaxed);
            SOFT_FRIEND.store(0, Relaxed);
            if let Ok(mut icons) = SOFT_ICONS.lock() {
                icons.clear();
            }
            if let Ok(mut s) = OCTO_SOFT.write() {
                *s = OctoSoft::default();
            }
        }
    };
    let (Some(cvars), Ok(me_tf)) = (cvars, me.single()) else {
        clear(&mut soft);
        return;
    };
    if cfg_cache.is_none() || cvars.is_changed() {
        *cfg_cache = Some(SoftCfg::read(&cvars));
    }
    let cfg = cfg_cache.unwrap();
    let (interact_on, interact_range, interact_hard, interact_arc) =
        (cfg.interact_on, cfg.interact_range, cfg.interact_hard, cfg.interact_arc);
    let locked = selection.guid.is_some() && cfg.with_locked == 0;
    let (enemy, friend) = (cfg.enemy, cfg.friend);
    let (enemy_on, friend_on) = (enemy.on && !locked, friend.on && !locked);

    // The selection's side, which the action context reads whether or not a side is on.
    let mut sel_enemy = false;
    let mut sel_friend = false;
    if let Some(sel) = selection.target {
        if let Ok((entity, guid, net, _, store)) = objects.get(sel) {
            let alive = store.is_some_and(|s| s.0.unit_health().unwrap_or(0) > 0);
            if matches!(net.kind, EntityKind::Unit | EntityKind::Player) && alive {
                let cursor = classify_one(&inputs, entity, guid.0, net.kind);
                sel_enemy = cursor.kind == CursorKind::Attack;
                sel_friend = !sel_enemy;
            }
        } else if selection.guid.is_some() {
            // Ourselves, the one unit the query leaves out.
            sel_friend = true;
        }
    }

    if !interact_on && !enemy_on && !friend_on {
        clear(&mut soft);
        if let Ok(mut s) = OCTO_SOFT.write() {
            s.selection_enemy = sel_enemy;
            s.selection_friend = sel_friend;
        }
        return;
    }

    let fwd = camera
        .iter()
        .next()
        .map(|(_, c)| c.forward().as_vec3())
        .unwrap_or(me_tf.forward().as_vec3());
    let flat_fwd = Vec2::new(fwd.x, fwd.z).normalize_or_zero();
    // Only the sides that are on reach out.
    let mut look: f32 = 0.0;
    if interact_on {
        look = look.max(LOOK).max(interact_range);
    }
    if enemy_on {
        look = look.max(enemy.range);
    }
    if friend_on {
        look = look.max(friend.range);
    }
    let widest = [
        (interact_on, interact_arc),
        (enemy_on, enemy.arc),
        (friend_on, friend.arc),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, a)| a)
    .fold(0.0f32, f32::max);
    let (mut b_interact, mut b_enemy, mut b_friend) =
        (Best::default(), Best::default(), Best::default());
    // Each candidate's cursor image and the point its icon sits on.
    let mut marks: std::collections::HashMap<Entity, (String, Vec3)> = Default::default();
    for (entity, guid, net, tf, store) in &objects {
        if !matches!(
            net.kind,
            EntityKind::Unit | EntityKind::Player | EntityKind::GameObject | EntityKind::Corpse
        ) {
            continue;
        }
        let d = tf.translation.distance(me_tf.translation);
        if d > look {
            continue;
        }
        let to = tf.translation - me_tf.translation;
        let flat = Vec2::new(to.x, to.z);
        let angle = if flat.length_squared() < 1e-4 || flat_fwd == Vec2::ZERO {
            0.0
        } else {
            flat.normalize().dot(flat_fwd).clamp(-1.0, 1.0).acos()
        };
        // Outside every side's arc: no classifier run.
        if angle > widest {
            continue;
        }
        let score = angle.to_degrees() * 0.25 + d;
        let cursor = classify_one(&inputs, entity, guid.0, net.kind);
        let unit = matches!(net.kind, EntityKind::Unit | EntityKind::Player);
        let alive = store.is_some_and(|s| s.0.unit_health().unwrap_or(0) > 0);
        let lift = if unit { 2.6 * tf.scale.y.max(0.5) } else { 1.5 };
        marks.insert(entity, (cursor.stem(), tf.translation + Vec3::Y * lift));
        if unit && alive && cursor.kind == CursorKind::Attack {
            if enemy_on && d <= enemy.range && angle <= enemy.arc {
                b_enemy.offer(score, entity, guid.0, soft.enemy.map(|e| e.0));
            }
            continue;
        }
        // A friend: a player, or a unit a player owns (a pet), that is no enemy.
        let player_side = net.kind == EntityKind::Player
            || store.is_some_and(|s| {
                s.0.unit_summoned_by()
                    .or_else(|| s.0.unit_created_by())
                    .is_some_and(|g| g != 0 && benilla_protocol::guid::is_player(g))
            });
        if unit && alive && player_side && friend_on && d <= friend.range && angle <= friend.arc {
            b_friend.offer(score, entity, guid.0, soft.friend.map(|e| e.0));
        }
        if interact_on
            && angle <= interact_arc
            && !matches!(
                cursor.kind,
                CursorKind::Point | CursorKind::Attack | CursorKind::Cast | CursorKind::Custom
            )
            && (d <= interact_range || (!interact_hard && !cursor.unable && d <= LOOK))
        {
            b_interact.offer(score, entity, guid.0, soft.interact.map(|e| e.0));
        }
    }
    soft.interact = b_interact.get();
    soft.enemy = b_enemy.get();
    soft.friend = b_friend.get();
    SOFT_INTERACT.store(soft.interact.map_or(0, |s| s.1), Relaxed);
    SOFT_ENEMY.store(soft.enemy.map_or(0, |s| s.1), Relaxed);
    SOFT_FRIEND.store(soft.friend.map_or(0, |s| s.1), Relaxed);
    if let Ok(mut icons) = SOFT_ICONS.lock() {
        icons.clear();
        if let Some((cam, cam_tf)) = camera.iter().next() {
            let size = cam.logical_viewport_size();
            for (side, held) in [(1u8, soft.enemy), (2, soft.friend), (3, soft.interact)] {
                let Some((entity, _)) = held else { continue };
                let Some((stem, at)) = marks.get(&entity) else { continue };
                let (Some(size), Ok(px)) = (size, cam.world_to_viewport(cam_tf, *at)) else {
                    continue;
                };
                icons.push(SoftIcon {
                    side,
                    x: px.x / size.x,
                    y: 1.0 - px.y / size.y,
                    stem: stem.clone(),
                });
            }
        }
    }
    if let Ok(mut s) = OCTO_SOFT.write() {
        *s = OctoSoft {
            enemy: soft.enemy,
            friend: soft.friend,
            selection_enemy: sel_enemy,
            selection_friend: sel_friend,
            auto_enemy: cvars.flag("TargetAutoEnemy").unwrap_or(true),
            auto_friend: cvars.flag("TargetAutoFriend").unwrap_or(false),
        };
    }
}

fn act(
    soft: Res<SoftTargets>,
    selection: Res<Selection>,
    hovered: Res<Hovered>,
    hovered_object: Res<HoveredObject>,
    index: Res<crate::net::GuidIndex>,
    mut out: MessageWriter<Interact>,
) {
    let entity = match INTERACT_REQUEST.swap(0, Relaxed) {
        1 => soft.interact.map(|s| s.0).or(selection.target),
        2 => hovered.target.or(hovered.corpse).or(hovered_object.target),
        3 => index.0.get(&INTERACT_GUID.load(Relaxed)).copied(),
        _ => return,
    };
    if let Some(entity) = entity {
        out.write(Interact(entity));
    }
}

/// PLAYER_SOFT_INTERACT_CHANGED(old, new), PLAYER_SOFT_ENEMY_CHANGED and
/// PLAYER_SOFT_FRIEND_CHANGED when a soft target changes; and the target a soft cast asked for
/// (`TargetAutoEnemy` / `TargetAutoFriend`), through SuperWoW's `TargetUnit(guid)`.
fn notify(
    soft: Res<SoftTargets>,
    mut told: Local<(Option<u64>, Option<u64>, Option<u64>)>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let now = (soft.interact.map(|s| s.1), soft.enemy.map(|s| s.1), soft.friend.map(|s| s.1));
    let select = OCTO_SOFT_SELECT.swap(0, Relaxed);
    if *told == now && select == 0 {
        return;
    }
    let g = |v: Option<u64>| match v {
        Some(v) => benilla_ui::script::ScriptValue::Str(format!("0x{v:016X}")),
        None => benilla_ui::script::ScriptValue::Nil,
    };
    let before = *told;
    *told = now;
    vm.run(|script| {
        let Some(script) = script else { return };
        if before.0 != now.0 {
            script.fire_event("PLAYER_SOFT_INTERACT_CHANGED", vec![g(before.0), g(now.0)]);
        }
        if before.1 != now.1 {
            script.fire_event("PLAYER_SOFT_ENEMY_CHANGED", vec![]);
        }
        if before.2 != now.2 {
            script.fire_event("PLAYER_SOFT_FRIEND_CHANGED", vec![]);
        }
        if select != 0 {
            let _ = script.run(&format!("TargetUnit(\"0x{select:016X}\")"));
        }
    });
}
