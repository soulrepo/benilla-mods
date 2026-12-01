//! The Interact Key (ClassicAPI's soft interact, `src/target/SoftInteract.cpp`): each frame, with
//! `SoftTargetInteract` on (2 keyboard and mouse, 3 always), the NPC, corpse or object nearest the
//! camera's forward that the cursor over it would show an interact mode for (the world cursor's
//! own classifier), within `SoftTargetInteractRange` (or nearer, usable right now, unless
//! `SoftTargetInteractRangeIsHard`) and `SoftTargetInteractArc` (0 dead ahead, 1 the front cone,
//! 2 anywhere). The bindings' requests interact with it as a right-click would.

use std::sync::atomic::Ordering::Relaxed;

use bevy::prelude::*;
use benilla_protocol::EntityKind;
use benilla_ui::script::octo_mods::classicapi::soft::{INTERACT_REQUEST, SOFT_INTERACT};

use crate::target::cursor_mode::{classify, CursorInputs, CursorKind};
use crate::target::{Hovered, HoveredObject, Interact, Selection};

/// Candidates are looked for out to this far, yards.
const LOOK: f32 = 20.0;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (pick, act).chain()).add_systems(Update, notify.after(act));
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn pick(
    cvars: Option<Res<crate::cvars::Cvars>>,
    me: Query<&Transform, With<crate::net::SelfPlayer>>,
    camera: Query<&GlobalTransform, With<benilla_world::view::WorldCamera>>,
    objects: Query<
        (Entity, &crate::net::Guid, &crate::net::NetEntity, &Transform),
        Without<crate::net::SelfPlayer>,
    >,
    inputs: CursorInputs,
    mut soft: Local<Option<Entity>>,
    mut soft_out: ResMut<SoftInteract>,
) {
    let off = || {
        SOFT_INTERACT.store(0, Relaxed);
        None
    };
    let Some(cvars) = cvars else { return };
    let mode = cvars.get("SoftTargetInteract").map(crate::cvars::record_float).unwrap_or(0.0) as i32;
    let Ok(me_tf) = me.single() else {
        *soft = off();
        soft_out.0 = None;
        return;
    };
    if mode < 2 {
        *soft = off();
        soft_out.0 = None;
        return;
    }
    let arc = cvars.get("SoftTargetInteractArc").map(crate::cvars::record_float).unwrap_or(0.0) as i32;
    let range = cvars.get("SoftTargetInteractRange").map(crate::cvars::record_float).unwrap_or(10.0).max(0.0);
    let hard = cvars.flag("SoftTargetInteractRangeIsHard").unwrap_or(false);
    let fwd = camera
        .iter()
        .next()
        .map(|c| c.forward().as_vec3())
        .unwrap_or(me_tf.forward().as_vec3());
    let flat_fwd = Vec2::new(fwd.x, fwd.z).normalize_or_zero();
    let max_angle = match arc {
        0 => 20f32.to_radians(),
        1 => 60f32.to_radians(),
        _ => std::f32::consts::PI,
    };
    let mut best: Option<(f32, Entity, u64)> = None;
    for (entity, guid, net, tf) in &objects {
        if !matches!(net.kind, EntityKind::Unit | EntityKind::Player | EntityKind::GameObject | EntityKind::Corpse) {
            continue;
        }
        let d = tf.translation.distance(me_tf.translation);
        if d > LOOK.max(range) {
            continue;
        }
        let to = tf.translation - me_tf.translation;
        let flat = Vec2::new(to.x, to.z);
        let angle = if flat.length_squared() < 1e-4 || flat_fwd == Vec2::ZERO {
            0.0
        } else {
            flat.normalize().dot(flat_fwd).clamp(-1.0, 1.0).acos()
        };
        if angle > max_angle {
            continue;
        }
        let mut hovered = Hovered::default();
        let mut object = HoveredObject::default();
        match net.kind {
            EntityKind::Unit | EntityKind::Player => {
                (hovered.target, hovered.guid) = (Some(entity), Some(guid.0));
            }
            EntityKind::Corpse => {
                (hovered.corpse, hovered.corpse_guid) = (Some(entity), Some(guid.0));
            }
            _ => (object.target, object.guid) = (Some(entity), Some(guid.0)),
        }
        let (cursor, _) = classify(&inputs, &hovered, &object);
        if matches!(
            cursor.kind,
            CursorKind::Point | CursorKind::Attack | CursorKind::Cast | CursorKind::Custom
        ) {
            continue;
        }
        let now = !cursor.unable;
        if d > range && (hard || !now) {
            continue;
        }
        // Nearer the line of sight first, then nearer the player; the one held keeps a small edge.
        let mut score = angle.to_degrees() * 0.25 + d;
        if *soft == Some(entity) {
            score -= 1.0;
        }
        if best.is_none_or(|(s, _, _)| score < s) {
            best = Some((score, entity, guid.0));
        }
    }
    *soft = best.map(|b| b.1);
    soft_out.0 = best.map(|b| (b.1, b.2));
    SOFT_INTERACT.store(best.map_or(0, |b| b.2), Relaxed);
}

/// This frame's soft-interact object.
#[derive(Resource, Default)]
pub(crate) struct SoftInteract(Option<(Entity, u64)>);

fn act(
    soft: Res<SoftInteract>,
    selection: Res<Selection>,
    hovered: Res<Hovered>,
    hovered_object: Res<HoveredObject>,
    mut out: MessageWriter<Interact>,
) {
    let entity = match INTERACT_REQUEST.swap(0, Relaxed) {
        1 => soft.0.map(|s| s.0).or(selection.target),
        2 => hovered.target.or(hovered.corpse).or(hovered_object.target),
        _ => return,
    };
    if let Some(entity) = entity {
        out.write(Interact(entity));
    }
}

/// PLAYER_SOFT_INTERACT_CHANGED(old, new) when the object changes.
fn notify(
    soft: Res<SoftInteract>,
    mut told: Local<Option<u64>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let now = soft.0.map(|s| s.1);
    if *told == now {
        return;
    }
    let g = |v: Option<u64>| match v {
        Some(v) => benilla_ui::script::ScriptValue::Str(format!("0x{v:016X}")),
        None => benilla_ui::script::ScriptValue::Nil,
    };
    let args = vec![g(*told), g(now)];
    *told = now;
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event("PLAYER_SOFT_INTERACT_CHANGED", args);
        }
    });
}
