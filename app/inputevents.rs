//! ClassicAPI's player and input events, app half:
//!
//! - `PLAYER_STARTED_MOVING` / `PLAYER_STOPPED_MOVING` and `PLAYER_STARTED_LOOKING` /
//!   `PLAYER_STOPPED_LOOKING` (`src/player/InputEvents.cpp`), edge-detected once a frame off the
//!   camera's input word, 1.12's `[InputControl+0x4]`: moving is the movement and autorun keys,
//!   or the right button with the left one or a turn key; looking latches on while the left button
//!   is held and the camera turns, and ends with the left button.
//! - `GLOBAL_MOUSE_DOWN` / `GLOBAL_MOUSE_UP(button)` (`src/input/GlobalMouse.cpp`), whether or
//!   not a frame takes the click.
//! - `PLAYER_MOUNT_DISPLAY_CHANGED` (`src/player/MountDisplay.cpp`): the player's mount display
//!   changed.
//! - `HEARTHSTONE_BOUND` (`src/player/HearthstoneBound.cpp`): `SMSG_PLAYERBOUND`.
//!
//! Deviation: the DLL fires the input pairs from its world tick and the mouse pair from the
//! input bus ahead of the interface; here all of them fire from the frame's update, after the
//! interface handled the input.

use std::sync::atomic::Ordering::Relaxed;

use bevy::prelude::*;
use benilla_ui::script::ScriptValue as V;

use crate::net::handlers::NetHandlerApp as _;

pub(super) fn build(app: &mut App) {
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::PlayerBound, bound).add_systems(Update, input_events);
}

fn bound(In(ev): In<benilla_protocol::SessionEvent>, mut vm: crate::script_calls::VmWith<()>) {
    if matches!(ev, benilla_protocol::SessionEvent::PlayerBound { .. }) {
        vm.run(|s| {
            if let Some(s) = s {
                s.fire_event("HEARTHSTONE_BOUND", Vec::new());
            }
        });
    }
}

/// The input word's bits (`player::camera::follow_cmd`).
const RIGHT_MOUSE: u32 = 0x1;
const LEFT_MOUSE: u32 = 0x2;
const MOVING_ANY: u32 = 0x10 | 0x20 | 0x40 | 0x80 | 0x1000;
const TURN_KEYS: u32 = 0x100 | 0x200;

#[derive(Default)]
struct Was {
    moving: bool,
    looking: bool,
    turning: bool,
    /// The body's heading a frame ago.
    ahead: Option<Vec3>,
    combo: Option<u64>,
    poi: Option<([f32; 2], u32)>,
    mount: Option<u32>,
}

fn input_events(
    me: Res<crate::net::SelfGuid>,
    mine: Query<(&crate::net::ObjectStore, &Transform), With<crate::net::SelfPlayer>>,
    marker: Option<Res<crate::poi_marker::PoiMarker>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    mut was: Local<Was>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let (Some(_), Ok((store, body))) = (me.0, mine.single()) else {
        // Before the login and at teardown: no stopped edge for the first valid frame.
        *was = Was::default();
        return;
    };
    let mut fire: Vec<(&str, Vec<V>)> = Vec::new();
    let word = crate::player::OCTO_INPUT_WORD.load(Relaxed);
    let moving = word & MOVING_ANY != 0
        || (word & RIGHT_MOUSE != 0 && word & (LEFT_MOUSE | TURN_KEYS) != 0);
    if moving != was.moving {
        was.moving = moving;
        fire.push((if moving { "PLAYER_STARTED_MOVING" } else { "PLAYER_STOPPED_MOVING" }, Vec::new()));
    }
    let free_look = word & LEFT_MOUSE != 0 && word & RIGHT_MOUSE == 0;
    let looking = free_look && (was.looking || crate::player::OCTO_LOOK_TURNED.load(Relaxed));
    if looking != was.looking {
        was.looking = looking;
        fire.push((if looking { "PLAYER_STARTED_LOOKING" } else { "PLAYER_STOPPED_LOOKING" }, Vec::new()));
    }
    // The mouse steers and the body has turned since it took hold (0.001 rad), until it lets go.
    let ahead = body.rotation * Vec3::NEG_Z;
    let turned = was.ahead.is_some_and(|a| a.angle_between(ahead) > 0.001);
    let turning = word & RIGHT_MOUSE != 0 && (was.turning || turned);
    was.ahead = Some(ahead);
    if turning != was.turning {
        was.turning = turning;
        fire.push((if turning { "PLAYER_STARTED_TURNING" } else { "PLAYER_STOPPED_TURNING" }, Vec::new()));
    }
    let combo = store.0.player_combo_target();
    if was.combo.is_some_and(|c| c != combo) {
        fire.push(("COMBO_TARGET_CHANGED", Vec::new()));
    }
    was.combo = Some(combo);
    // The same directions asked again restart the clock without a new event; upstream sends one.
    let poi = marker.as_deref().and_then(|m| m.poi.as_ref()).map(|p| ([p.pos[0], p.pos[1]], p.continent_id));
    if poi != was.poi {
        was.poi = poi;
        fire.push(("DYNAMIC_GOSSIP_POI_UPDATED", Vec::new()));
    }
    let mount = store.0.unit_mount_display_id();
    if was.mount.is_some_and(|m| m != mount) {
        fire.push(("PLAYER_MOUNT_DISPLAY_CHANGED", Vec::new()));
    }
    was.mount = Some(mount);
    if let Some(mouse) = mouse {
        let name = |b: &MouseButton| match b {
            MouseButton::Left => Some("LeftButton"),
            MouseButton::Right => Some("RightButton"),
            MouseButton::Middle => Some("MiddleButton"),
            MouseButton::Back => Some("Button4"),
            MouseButton::Forward => Some("Button5"),
            _ => None,
        };
        for b in mouse.get_just_pressed() {
            if let Some(n) = name(b) {
                fire.push(("GLOBAL_MOUSE_DOWN", vec![V::Str(n.to_string())]));
            }
        }
        for b in mouse.get_just_released() {
            if let Some(n) = name(b) {
                fire.push(("GLOBAL_MOUSE_UP", vec![V::Str(n.to_string())]));
            }
        }
    }
    if fire.is_empty() {
        return;
    }
    vm.run(|s| {
        let Some(s) = s else { return };
        for (event, args) in fire {
            s.fire_event(event, args);
        }
    });
}
