//! What `lua/modelscene.lua` needs of a `ModelScene` and its actors (`model/Scene.cpp`,
//! `model/SceneActor.cpp`): the state Lua holds, put on the panes the host draws, and back what
//! the host read off the models.

use mlua::{Lua, Table, Value, Variadic};

use crate::script::live::{ask, LiveQuery};
use crate::script::object::{frame_handle_of, frame_wrapper};
use crate::script::Model;
use crate::widget::{
    KindState, ModelLight, ModelState, OctoActor, OctoActorEvent, OctoRest, OctoScene,
    OCTO_ACTOR_EVENTS,
};

/// A character's look: race, sex, skin, face, hair style, hair colour, facial hair.
pub type Body = [u8; 7];

/// The looks `SetModelByCharacterAppearance` asked for, each a display of its own from
/// [`FIRST_BODY`] on, which the host adds to its table.
pub static BODIES: std::sync::Mutex<Vec<Body>> = std::sync::Mutex::new(Vec::new());
pub const FIRST_BODY: u32 = 0x4000_0000;

/// A model file by what names it.
pub enum ModelFile {
    /// A creature display: its file and its own scale.
    Display(u32),
    /// A game object display.
    Object(u32),
    /// The effect a spell's area shows (`SpellVisual`'s area kit's file).
    Area(u32),
}

pub struct ModelFileNow(pub ModelFile);

impl LiveQuery for ModelFileNow {
    type Answer = Option<(String, f32)>;
}

fn with_pane<R>(lua: &Lua, pane: &Table, f: impl FnOnce(&mut ModelState) -> R) -> mlua::Result<R> {
    let h = frame_handle_of(lua, pane)?;
    let mut model = lua.app_data_mut::<Model>().expect("model app_data");
    match model.arena.frame_mut(h).map(|f| &mut f.kind_state) {
        Some(KindState::Model(m)) => Ok(f(m)),
        _ => Err(mlua::Error::runtime("Wrong object type for member function")),
    }
}

fn three(v: &[f32], at: usize) -> [f32; 3] {
    std::array::from_fn(|i| v.get(at + i).copied().unwrap_or(0.0))
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_scene(frame, eye 3, forward 3, up 3, fov, near, far, insets 4, translation 2)
    g.set(
        "__classicapi_scene",
        lua.create_function(|lua, (frame, v): (Table, Variadic<f32>)| {
            let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
            with_pane(lua, &frame, |m| {
                if let Some(c) = &mut m.character {
                    c.octo.scene = Some(Box::new(OctoScene {
                        eye: three(&v, 0),
                        forward: three(&v, 3),
                        up: three(&v, 6),
                        fov: at(9),
                        near: at(10),
                        far: at(11),
                        insets: std::array::from_fn(|i| at(12 + i)),
                        shift: [at(16), at(17)],
                    }));
                }
            })
        })?,
    )?;
    // __classicapi_scene_light(frame, visible, point, vector 3, ambient 3, diffuse 3)
    g.set(
        "__classicapi_scene_light",
        lua.create_function(|lua, (frame, enabled, omni, v): (Table, bool, bool, Variadic<f32>)| {
            with_pane(lua, &frame, |m| {
                m.light = ModelLight {
                    enabled,
                    omni,
                    vector: three(&v, 0),
                    ambient: three(&v, 3),
                    diffuse: three(&v, 6),
                };
            })
        })?,
    )?;
    // __classicapi_scene_fog(frame, 0xRRGGBB, near, far)
    g.set(
        "__classicapi_scene_fog",
        lua.create_function(|lua, (frame, color, near, far): (Table, f64, f32, f32)| {
            with_pane(lua, &frame, |m| {
                m.fog = true;
                (m.fog_color, m.fog_near, m.fog_far) = (0xff00_0000 | color as u32, near, far);
            })
        })?,
    )?;
    // __classicapi_actor(frame, scene, parent or nil, attachment, highlighted, paused, wants
    // seats, position 3, yaw, pitch, roll, scale, centre 3, alpha, speed)
    g.set(
        "__classicapi_actor",
        lua.create_function(
            |lua, (frame, scene, parent, id, lit, paused, seats, v): (
                Table, Table, Option<Table>, u16, bool, bool, bool, Variadic<f32>,
            )| {
                let scene = frame_handle_of(lua, &scene)?;
                let on = parent.map(|p| frame_handle_of(lua, &p)).transpose()?.map(|h| (h, id));
                let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
                with_pane(lua, &frame, |m| {
                    let Some(c) = &mut m.character else { return };
                    let was = c.octo.actor.take();
                    let kept = was.map(|a| (a.file.clone(), a.facts.clone(), a.seats.clone()));
                    let (file, facts, old) = kept.unwrap_or_default();
                    c.octo.actor = Some(Box::new(OctoActor {
                        scene,
                        file,
                        position: three(&v, 0),
                        turn: three(&v, 3),
                        scale: at(6),
                        center: three(&v, 7),
                        alpha: at(10),
                        lit,
                        paused,
                        speed: at(11),
                        on,
                        facts,
                        seats: old,
                        seats_wanted: seats,
                    }));
                })
            },
        )?,
    )?;
    // __classicapi_actor_file(frame, path or nil): the file it shows, in place of any unit or
    // display; nil before one of those is set
    g.set(
        "__classicapi_actor_file",
        lua.create_function(|lua, (frame, path): (Table, Option<String>)| {
            with_pane(lua, &frame, |m| {
                let Some(c) = &mut m.character else { return };
                let Some(a) = &mut c.octo.actor else { return };
                a.file = path.as_deref().map(Into::into);
                if path.is_some() {
                    (c.guid, c.display) = (0, 0);
                    c.request_build();
                }
            })
        })?,
    )?;
    // __classicapi_actor_play(frame, animation, variation, blend, offset ms)
    g.set(
        "__classicapi_actor_play",
        lua.create_function(|lua, (frame, id, variation, blend, ms): (Table, f64, i32, bool, f64)| {
            with_pane(lua, &frame, |m| {
                let Some(c) = &mut m.character else { return };
                let id = id as u16;
                c.octo.do_blend = blend;
                c.octo.rest = Some(OctoRest { anim_id: id, variation, frozen: None });
                c.octo.rest_pending = false;
                c.arm(id, blend, ms.max(0.0) as u32);
            })
        })?,
    )?;
    // __classicapi_actor_kit(frame, serial to drop, kit, one-shot) -> serial: 0 for no kit
    g.set(
        "__classicapi_actor_kit",
        lua.create_function(|lua, (frame, old, kit, once): (Table, u64, u32, bool)| {
            with_pane(lua, &frame, |m| {
                let Some(c) = &mut m.character else { return 0 };
                c.octo.kits.retain(|k| k.2 != old);
                if kit == 0 {
                    return 0;
                }
                c.octo.kit_serial += 1;
                let serial = c.octo.kit_serial;
                c.octo.kits.push((kit, once, serial));
                serial
            })
        })?,
    )?;
    // __classicapi_actor_facts(frame) -> { box, collision, radius, attachments = { [id] = {} },
    // sequences = { [animation] = { [variation] = {} } } }, nil while no model stands
    g.set(
        "__classicapi_actor_facts",
        lua.create_function(|lua, frame: Table| {
            let facts = with_pane(lua, &frame, |m| {
                m.character.as_ref().and_then(|c| c.octo.actor.as_ref()?.facts.clone())
            })?;
            let Some(facts) = facts else { return Ok(None) };
            let t = lua.create_table()?;
            t.raw_set("box", facts.model_box.map(Vec::from))?;
            t.raw_set("collision", facts.collision.map(Vec::from))?;
            t.raw_set("radius", facts.radius)?;
            let seats = lua.create_table()?;
            for (id, at) in &facts.attachments {
                if !seats.contains_key(*id)? {
                    seats.raw_set(*id, at.to_vec())?;
                }
            }
            t.raw_set("attachments", seats)?;
            let anims = lua.create_table()?;
            for (id, variation, bounds) in &facts.sequences {
                let row = match anims.raw_get::<Value>(*id)? {
                    Value::Table(row) => row,
                    _ => {
                        let row = lua.create_table()?;
                        anims.raw_set(*id, row.clone())?;
                        row
                    }
                };
                row.raw_set(*variation, bounds.to_vec())?;
            }
            t.raw_set("sequences", anims)?;
            Ok(Some(t))
        })?,
    )?;
    // __classicapi_actor_seat(frame, attachment) -> x, y, z in the scene, nil when not known yet
    g.set(
        "__classicapi_actor_seat",
        lua.create_function(|lua, (frame, id): (Table, u16)| {
            let at = with_pane(lua, &frame, |m| {
                let a = m.character.as_ref()?.octo.actor.as_ref()?;
                a.seats.as_ref()?.iter().find(|s| s.0 == id).map(|s| s.1)
            })?;
            Ok((at.map(|p| p[0]), at.map(|p| p[1]), at.map(|p| p[2])))
        })?,
    )?;
    // __classicapi_actor_events() -> { frame, loaded, … } since the last call, nil for none
    g.set(
        "__classicapi_actor_events",
        lua.create_function(|lua, ()| {
            let events = OCTO_ACTOR_EVENTS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
            if events.is_empty() {
                return Ok(None);
            }
            let list = lua.create_table()?;
            for (h, what) in events {
                let id = {
                    let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                    if model.arena.frame(h).is_none() {
                        continue;
                    }
                    model.frame_id(h)
                };
                list.push(frame_wrapper(lua, id)?)?;
                list.push(what == OctoActorEvent::Loaded)?;
            }
            Ok(Some(list))
        })?,
    )?;
    // __classicapi_model_file("display"|"object"|"area", id) -> path, scale
    g.set(
        "__classicapi_model_file",
        lua.create_function(|lua, (what, id): (String, f64)| {
            let id = if id >= 0.0 { id as u32 } else { 0 };
            let file = match what.as_str() {
                "display" => ModelFile::Display(id),
                "object" => ModelFile::Object(id),
                _ => ModelFile::Area(id),
            };
            let found = ask(lua, &ModelFileNow(file)).flatten();
            Ok((found.as_ref().map(|f| f.0.clone()), found.map(|f| f.1)))
        })?,
    )?;
    // __classicapi_body_display(race, sex, skin, face, hair style, hair colour, facial hair) -> its
    // display, nil for no such body
    g.set(
        "__classicapi_body_display",
        lua.create_function(|_, v: Variadic<f64>| {
            let body: Body = std::array::from_fn(|i| v.get(i).map_or(0, |n| n.clamp(0.0, 255.0) as u8));
            if body[1] > 1 || !super::creature::has_race(u32::from(body[0])) {
                return Ok(None);
            }
            let mut known = BODIES.lock().unwrap_or_else(|e| e.into_inner());
            let at = known.iter().position(|b| *b == body).unwrap_or_else(|| {
                known.push(body);
                known.len() - 1
            });
            Ok(Some(FIRST_BODY + at as u32))
        })?,
    )?;
    // __classicapi_guid_display(guid) -> the display of that unit, nil when the client holds none
    g.set(
        "__classicapi_guid_display",
        lua.create_function(|lua, guid: String| {
            let hex = guid.strip_prefix("0x").or_else(|| guid.strip_prefix("0X"));
            let guid = hex.and_then(|h| u64::from_str_radix(h, 16).ok());
            Ok(guid.and_then(|g| ask(lua, &super::modelpane::UnitDisplayNow(g)).flatten()))
        })?,
    )?;
    // __classicapi_apply_template(frame, frame type, templates)
    g.set(
        "__classicapi_apply_template",
        lua.create_function(|lua, (frame, kind, name): (Table, String, String)| {
            let report = crate::loader::apply_template(lua, &frame, &kind, &name);
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            for log in report.errors {
                model.record_error(log);
            }
            for w in report.warnings {
                model.record_warning(w);
            }
            Ok(())
        })?,
    )?;
    Ok(())
}
