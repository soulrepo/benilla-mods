//! ClassicAPI's sound functions (`sound/Play.cpp`, `sound/ItemSound.cpp`, `sound/VocalError.cpp`,
//! `sound/Mute.cpp`): plays by kit ID with a handle to stop, watch and measure them by, and the
//! files a mute keeps from opening.
//!
//! The app opens a play after the call, so a play the mixer turns down (its caps, a muted file of a
//! kit) answers a handle whose sound is over at once.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::time::Instant;

use mlua::{Lua, MultiValue, Table, Value};

use crate::script::live::{ask, LiveQuery};
use crate::script::sound::{OctoBus, OctoSound, OctoSource, SoundRequest};
use crate::script::Model;

/// Whether kit `id` has a row.
pub struct KitNow(pub u32);
impl LiveQuery for KitNow {
    type Answer = bool;
}
/// Whether an interface sound has this name.
pub struct KitNamedNow(pub String);
impl LiveQuery for KitNamedNow {
    type Answer = bool;
}
/// Whether a sound file is there to open.
pub struct SoundFileNow(pub String);
impl LiveQuery for SoundFileNow {
    type Answer = bool;
}
/// The kit of an item's sound: the item, then 0 pickup, 1 drop, 2 use, 3 close.
pub struct ItemKitNow(pub u32, pub u32);
impl LiveQuery for ItemKitNow {
    type Answer = Option<u32>;
}
/// The kit the player's race and sex speak an error line with.
pub struct VocalKitNow(pub u32);
impl LiveQuery for VocalKitNow {
    type Answer = Option<u32>;
}

const RECENT: usize = 64;
/// Frames a play may take to show among the channels before it counts as over.
const OPENING: u32 = 3;

struct Playing {
    notify: bool,
    /// The volume it plays at, `None` until the app first lists it.
    volume: Option<f32>,
    waited: u32,
}

struct Recent {
    file: String,
    at: Instant,
    muted: bool,
}

#[derive(Default)]
struct Sounds {
    next: u32,
    playing: HashMap<u32, Playing>,
    ended: Vec<u32>,
    muted: HashSet<String>,
    recent: VecDeque<Recent>,
}

static SOUNDS: Mutex<Option<Sounds>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Sounds) -> R) -> R {
    f(SOUNDS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

/// `Common::FoldPathChar`: case and slash direction do not tell files apart.
fn fold(path: &str) -> String {
    path.chars().map(|c| if c == '/' { '\\' } else { c.to_ascii_lowercase() }).collect()
}

/// A file is about to open: noted as recent, and refused when muted.
pub fn opening(path: &str) -> bool {
    with(|s| {
        let key = fold(path);
        let muted = s.muted.contains(&key);
        let at = s.recent.iter().position(|r| fold(&r.file) == key);
        let file = at.and_then(|i| s.recent.remove(i)).map_or_else(|| path.to_owned(), |r| r.file);
        s.recent.push_front(Recent { file, at: Instant::now(), muted });
        s.recent.truncate(RECENT);
        muted
    })
}

/// The app's sounds with a handle this frame; one that left the list is over.
pub fn seat_playing(live: impl Iterator<Item = (u32, f32)>) {
    let live: HashMap<u32, f32> = live.collect();
    with(|s| {
        let mut over = Vec::new();
        for (&handle, p) in &mut s.playing {
            if let Some(&v) = live.get(&handle) {
                p.volume = Some(v);
            } else {
                p.waited += 1;
                if p.volume.is_some() || p.waited > OPENING {
                    over.push((handle, p.notify));
                }
            }
        }
        for (handle, notify) in over {
            s.playing.remove(&handle);
            if notify {
                s.ended.push(handle);
            }
        }
    });
}

/// Whether any sound with a handle plays.
pub fn any_playing() -> bool {
    with(|s| !s.playing.is_empty())
}

struct Options {
    bus: OctoBus,
    no_duplicates: bool,
    notify: bool,
    volume: Option<f32>,
}

const PLAIN: Options = Options { bus: OctoBus::Sfx, no_duplicates: false, notify: false, volume: None };

fn queue(lua: &Lua, source: OctoSource, o: &Options) -> Option<u32> {
    let mut model = lua.app_data_mut::<Model>().expect("model app_data");
    if model.sound_suppression != 0 && !matches!(source, OctoSource::File(_)) {
        return None;
    }
    let handle = with(|s| {
        s.next = s.next.wrapping_add(1).max(1);
        s.playing.insert(s.next, Playing { notify: o.notify, volume: None, waited: 0 });
        s.next
    });
    model.sound_queue.push(SoundRequest::Octo(OctoSound {
        handle,
        source,
        bus: o.bus,
        no_duplicates: o.no_duplicates,
        volume: o.volume,
    }));
    Some(handle)
}

fn play_kit(lua: &Lua, id: f64, o: &Options) -> Option<u32> {
    let id = id as i64;
    let id = u32::try_from(id).ok().filter(|&i| i > 0)?;
    if !ask(lua, &KitNow(id)).unwrap_or(true) {
        return None;
    }
    queue(lua, OctoSource::Kit(id), o)
}

/// `ChannelArg`: only a string names a channel, and an unknown one is the sound effects'.
fn bus(v: &Value) -> OctoBus {
    let Value::String(s) = v else { return OctoBus::Sfx };
    match s.to_string_lossy().to_ascii_lowercase().as_str() {
        "master" => OctoBus::Master,
        "music" => OctoBus::Music,
        "ambience" => OctoBus::Ambience,
        _ => OctoBus::Sfx,
    }
}

/// A kit plays on the sound effects' channel unless it is told Master or Music.
fn kit_bus(v: &Value) -> OctoBus {
    match bus(v) {
        OctoBus::Ambience => OctoBus::Sfx,
        b => b,
    }
}

fn truthy(v: &Value) -> bool {
    !matches!(v, Value::Nil | Value::Boolean(false))
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

/// `lua_isnumber`: a string that reads as one counts.
fn numeric(v: &Value) -> Option<f64> {
    match v {
        Value::String(s) => s.to_string_lossy().trim().parse().ok(),
        v => number(v),
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.to_string_lossy()),
        Value::Number(n) => Some(format!("{n}")),
        Value::Integer(n) => Some(format!("{n}")),
        _ => None,
    }
}

fn answer(handle: Option<u32>) -> (bool, Option<u32>) {
    (handle.is_some(), handle)
}

fn usage(text: &str) -> mlua::Error {
    mlua::Error::RuntimeError(text.to_owned())
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let c: Table = match g.get::<Value>("C_Sound")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    c.set(
        "PlaySound",
        lua.create_function(|lua, (id, channel, no_dup, finish): (Value, Value, Value, Value)| {
            let Some(id) = number(&id) else {
                return Err(usage(
                    "Usage: C_Sound.PlaySound(soundKitID [, uiSoundSubType, forceNoDuplicates, runFinishCallback])",
                ));
            };
            let o = Options {
                bus: kit_bus(&channel),
                no_duplicates: truthy(&no_dup),
                notify: truthy(&finish),
                volume: None,
            };
            Ok(answer(play_kit(lua, id, &o)))
        })?,
    )?;
    c.set(
        "PlaySoundWithOptions",
        lua.create_function(|lua, params: Value| {
            let Value::Table(t) = params else {
                return Err(usage("Usage: C_Sound.PlaySoundWithOptions(params)"));
            };
            let volume = number(&t.get("volumeOverride")?).filter(|v| *v >= 0.0);
            let o = Options {
                bus: OctoBus::Sfx,
                no_duplicates: truthy(&t.get("forceNoDuplicates")?),
                notify: truthy(&t.get("runFinishCallback")?),
                volume: volume.map(|v| v as f32),
            };
            Ok(answer(play_kit(lua, number(&t.get("soundKitID")?).unwrap_or(0.0), &o)))
        })?,
    )?;
    c.set(
        "GetSoundScaledVolume",
        lua.create_function(|_, handle: Value| {
            let Some(h) = numeric(&handle) else { return Ok(None) };
            Ok(with(|s| s.playing.get(&(h as u32)).map(|p| p.volume.map_or(1.0, f64::from))))
        })?,
    )?;
    c.set(
        "IsPlaying",
        lua.create_function(|_, handle: Value| {
            Ok(numeric(&handle).is_some_and(|h| with(|s| s.playing.contains_key(&(h as u32)))))
        })?,
    )?;
    // The item's ID is worked out by the Lua half, off its location argument.
    g.set(
        "__classicapi_item_sound",
        lua.create_function(|lua, (kind, item): (f64, u32)| {
            if (0.0..4.0).contains(&kind) {
                if let Some(kit) = ask(lua, &ItemKitNow(item, kind as u32)).flatten() {
                    play_kit(lua, f64::from(kit), &PLAIN);
                }
            }
            Ok(())
        })?,
    )?;
    c.set(
        "PlayVocalErrorSound",
        lua.create_function(|lua, id: Value| {
            let Some(id) = numeric(&id) else {
                return Err(usage("Usage: C_Sound.PlayVocalErrorSound(vocalErrorSoundID)"));
            };
            let line = u32::try_from(id as i64).ok();
            if let Some(kit) = line.and_then(|l| ask(lua, &VocalKitNow(l)).flatten()) {
                play_kit(lua, f64::from(kit), &PLAIN);
            }
            Ok(())
        })?,
    )?;
    c.set(
        "GetRecentSoundFiles",
        lua.create_function(|lua, ()| {
            let now: f64 = lua.globals().get::<mlua::Function>("GetTime")?.call(())?;
            let rows: Vec<(String, f64, bool)> = with(|s| {
                let row = |r: &Recent| (r.file.clone(), r.at.elapsed().as_secs_f64(), r.muted);
                s.recent.iter().map(row).collect()
            });
            let out = lua.create_table()?;
            for (i, (file, ago, muted)) in rows.into_iter().enumerate() {
                let t = lua.create_table()?;
                t.set("file", file)?;
                t.set("time", ((now - ago) * 1000.0).floor())?;
                t.set("muted", muted)?;
                out.set(i + 1, t)?;
            }
            Ok(out)
        })?,
    )?;
    g.set("C_Sound", c)?;

    // A number plays a kit; anything else is the stock function, by name.
    let stock: mlua::Function = g.get("PlaySound")?;
    g.set(
        "PlaySound",
        lua.create_function(move |lua, args: MultiValue| {
            if let Some(id) = args.front().and_then(number) {
                let (ok, handle) = answer(play_kit(lua, id, &PLAIN));
                let handle = handle.map_or(Value::Nil, |h| Value::Number(f64::from(h)));
                return Ok(MultiValue::from_iter([Value::Boolean(ok), handle]));
            }
            stock.call::<MultiValue>(args)
        })?,
    )?;
    g.set(
        "PlaySoundFile",
        lua.create_function(|lua, (file, channel): (Value, Value)| {
            let Some(path) = text(&file) else {
                return Err(usage(
                    "Usage: PlaySoundFile(\"soundfile\", optional[\"SFX\",\"Music\",\"Ambience\" or \"Master\"])",
                ));
            };
            let muted = with(|s| s.muted.contains(&fold(&path)));
            let there = ask(lua, &SoundFileNow(path.clone())).unwrap_or(true);
            if muted || !there {
                if muted {
                    opening(&path);
                }
                return Ok(answer(None));
            }
            let o = Options { bus: bus(&channel), ..PLAIN };
            Ok(answer(queue(lua, OctoSource::File(path), &o)))
        })?,
    )?;
    g.set(
        "StopSound",
        lua.create_function(|lua, (handle, fade): (Value, Value)| {
            let Some(handle) = number(&handle).map(|h| h as u32) else { return Ok(()) };
            if with(|s| s.playing.contains_key(&handle)) {
                let ms = number(&fade).map_or(0, |f| f.max(0.0) as u64);
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                model.sound_queue.push(SoundRequest::OctoStop(handle, ms));
            }
            Ok(())
        })?,
    )?;
    g.set(
        "MuteSoundFile",
        lua.create_function(|_, file: Value| {
            let Some(path) = text(&file).filter(|p| !p.is_empty()) else { return Ok(false) };
            with(|s| s.muted.insert(fold(&path)));
            Ok(true)
        })?,
    )?;
    g.set(
        "UnmuteSoundFile",
        lua.create_function(|_, file: Value| {
            let Some(path) = text(&file).filter(|p| !p.is_empty()) else { return Ok(false) };
            Ok(with(|s| s.muted.remove(&fold(&path))))
        })?,
    )?;
    // The handles whose sounds ended since the last call, and whether any left will report.
    g.set(
        "__classicapi_sounds_ended",
        lua.create_function(|lua, ()| {
            let (ended, more) = with(|s| (std::mem::take(&mut s.ended), s.playing.values().any(|p| p.notify)));
            Ok((lua.create_sequence_from(ended)?, more))
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn plays_answer_handles_and_mutes_hold() {
        let mut s = crate::script::UiScript::new().unwrap();
        s.run(
            r#"local ok, h = C_Sound.PlaySound(850, "Master") assert(ok == true and C_Sound.IsPlaying(h))
               local ok2, h2 = PlaySoundFile("Sound\\octo.wav", "Music") assert(ok2 and h2 ~= h)
               assert(MuteSoundFile("Sound/Octo2.wav") and PlaySoundFile("SOUND\\octo2.wav") == false)
               local r = C_Sound.GetRecentSoundFiles()[1] assert(r.muted and r.file == "SOUND\\octo2.wav")
               assert(UnmuteSoundFile("sound\\octo2.wav") and not UnmuteSoundFile("sound\\octo2.wav"))
               assert(not pcall(C_Sound.PlaySound, "850") and C_Sound.PlaySound(-1) == false)"#,
        )
        .unwrap();
    }
}
