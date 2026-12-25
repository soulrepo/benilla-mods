//! The players the server named (`player/Info.cpp`, `player/NameCache.cpp`): `GetPlayerInfoByGUID`,
//! `C_PlayerCache`, and the file that keeps them between sessions while `SetEnabled` has it on.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mlua::{Lua, MultiValue, Value};

const FLUSH: Duration = Duration::from_secs(5 * 60);
/// `kMaxClassID` and `kMaxRaceID`.
const MAX_ID: u8 = 16;
/// `PLAYER_INFO_NAME_SIZE` and `PLAYER_INFO_REALM_SIZE`, the ends of their strings counted.
const NAME: usize = 48;
const REALM: usize = 256;

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    name: String,
    realm: String,
    class: u8,
    race: u8,
    sex: u8,
    /// The server named them this session, which holds whether the file is on or not.
    live: bool,
}

#[derive(Default)]
struct Players {
    by_guid: HashMap<u64, Entry>,
    /// Full names in lower case.
    by_name: HashMap<String, u64>,
    enabled: bool,
    dirty: bool,
    dir: Option<PathBuf>,
    file: Option<PathBuf>,
    realm: String,
    saved: Option<Instant>,
}

static PLAYERS: Mutex<Option<Players>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Players) -> T) -> T {
    f(PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default))
}

fn clean(s: &str, size: usize) -> String {
    let mut out: String = s.chars().filter(|c| !matches!(c, '\t' | '\r' | '\n')).collect();
    while out.len() >= size {
        out.pop();
    }
    out
}

fn squeeze(realm: &str) -> String {
    realm.chars().filter(|c| !matches!(c, ' ' | '\t')).collect::<String>().to_lowercase()
}

impl Players {
    fn full(&self, name: &str, realm: &str) -> String {
        let (name, realm) = (name.to_lowercase(), squeeze(realm));
        if name.is_empty() || realm.is_empty() || realm == squeeze(&self.realm) {
            return name;
        }
        format!("{name}-{realm}")
    }

    fn erase(&mut self, guid: u64) -> bool {
        let Some(e) = self.by_guid.remove(&guid) else { return false };
        let full = self.full(&e.name, &e.realm);
        if self.by_name.get(&full) == Some(&guid) {
            self.by_name.remove(&full);
        }
        true
    }

    /// `Upsert`: what is not known leaves what was.
    fn put(&mut self, guid: u64, mut e: Entry) {
        if guid == 0 || e.name.is_empty() {
            return;
        }
        let full = self.full(&e.name, &e.realm);
        if let Some(other) = self.by_name.get(&full).copied().filter(|g| *g != guid) {
            self.erase(other);
        }
        if let Some(old) = self.by_guid.get(&guid).cloned() {
            for (new, old) in [(&mut e.class, old.class), (&mut e.race, old.race), (&mut e.sex, old.sex)] {
                if *new == 0 {
                    *new = old;
                }
            }
            e.live |= old.live;
            if e == old {
                return;
            }
            self.erase(guid);
        }
        self.by_name.insert(full, guid);
        self.by_guid.insert(guid, e);
        self.dirty = true;
    }

    fn get(&self, guid: u64) -> Option<&Entry> {
        self.by_guid.get(&guid).filter(|e| e.live || self.enabled)
    }

    fn load(&mut self) {
        let Some(text) = self.file.as_deref().and_then(|f| std::fs::read_to_string(f).ok()) else { return };
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let cells: Vec<&str> = line.split('\t').collect();
            let [guid, name, realm, class, race, sex] = cells[..] else { continue };
            let (Ok(guid), Ok(class), Ok(race), Ok(sex)) =
                (u64::from_str_radix(guid, 16), class.parse(), race.parse(), sex.parse())
            else {
                continue;
            };
            // Whom the server named already is the server's.
            if class > MAX_ID || race > MAX_ID || sex > 1 || self.by_guid.contains_key(&guid) {
                continue;
            }
            self.put(guid, Entry { name: clean(name, NAME), realm: clean(realm, REALM), class, race, sex, live: false });
        }
        self.dirty = false;
    }

    fn save(&mut self) {
        let Some(file) = self.file.clone().filter(|_| self.enabled && self.dirty) else { return };
        let mut out = String::from(
            "# ClassicAPI name cache v5 (per-realm, shared across accounts)\n\
             # guid\tname\trealm\tclassID\traceID\tsex\n",
        );
        let mut rows: Vec<_> = self.by_guid.iter().collect();
        rows.sort_by_key(|(g, _)| **g);
        for (guid, e) in rows {
            out += &format!("{guid:X}\t{}\t{}\t{}\t{}\t{}\n", e.name, e.realm, e.class, e.race, e.sex);
        }
        // What cannot be written now is tried at the next flush.
        self.dirty = write(&file, &out).is_err();
        self.saved = Some(Instant::now());
    }

    fn settings(&self) -> Option<PathBuf> {
        Some(self.dir.as_deref()?.join("settings.txt"))
    }
}

fn write(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("txt.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, file)
}

/// The realm the files are of now, and their folder.
pub fn realm(dir: PathBuf, file: PathBuf, realm: &str) {
    with(|p| {
        if p.file.as_ref() == Some(&file) {
            return;
        }
        p.save();
        *p = Players { realm: realm.to_string(), dir: Some(dir), file: Some(file), ..Default::default() };
        p.enabled = p
            .settings()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .is_some_and(|t| t.lines().any(|l| matches!(l, "PersistentNameCacheEnabled=1" | "PersistentNameCacheEnabled=true")));
        if p.enabled {
            p.load();
        }
    });
}

/// The server named a player: `(race, class, sex)`.
pub fn named(guid: u64, name: &str, (race, class, sex): (u8, u8, u8)) {
    if class == 0 || class > MAX_ID {
        return;
    }
    with(|p| {
        p.put(guid, Entry {
            name: clean(name, NAME),
            realm: String::new(),
            class,
            race: if race <= MAX_ID { race } else { 0 },
            sex: sex.min(1),
            live: true,
        });
    });
}

pub fn gone(guid: u64) {
    with(|p| p.dirty |= p.erase(guid));
}

/// The session's names go; the file's stay.
pub fn cleared() {
    with(|p| {
        p.save();
        if p.enabled {
            p.by_guid.values_mut().for_each(|e| e.live = false);
        } else {
            p.by_guid.clear();
            p.by_name.clear();
        }
    });
}

/// Every five minutes, and as the client ends (`now`).
pub fn flush(now: bool) {
    with(|p| {
        if p.dirty && p.enabled && (now || p.saved.is_none_or(|t| t.elapsed() >= FLUSH)) {
            p.save();
        }
    });
}

fn guid_arg(v: &Value) -> Option<u64> {
    let Value::String(s) = v else { return None };
    let s = s.to_string_lossy();
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(&s);
    u64::from_str_radix(hex, 16).ok().filter(|g| *g != 0)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_player(guid) -> classID, raceID, sex, name, realm
    g.set(
        "__classicapi_player",
        lua.create_function(|lua, guid: Value| {
            let Some(e) = guid_arg(&guid).and_then(|g| with(|p| p.get(g).cloned())) else {
                return Ok(MultiValue::new());
            };
            Ok(MultiValue::from_vec(vec![
                Value::Integer(e.class.into()),
                Value::Integer(e.race.into()),
                Value::Integer(e.sex.into()),
                Value::String(lua.create_string(&e.name)?),
                Value::String(lua.create_string(&e.realm)?),
            ]))
        })?,
    )?;
    // __classicapi_player_named(name[-realm]) -> guid
    g.set(
        "__classicapi_player_named",
        lua.create_function(|_, name: String| {
            Ok(with(|p| {
                let (n, realm) = name.split_once('-').unwrap_or((&name, ""));
                let guid = *p.by_name.get(&p.full(n, realm))?;
                p.get(guid).map(|_| format!("0x{guid:016X}"))
            }))
        })?,
    )?;
    // __classicapi_player_remember(guid, name[-realm], classID, raceID, sex) -> taken
    g.set(
        "__classicapi_player_remember",
        lua.create_function(|_, (guid, name, class, race, sex): (Value, String, u8, u8, u8)| {
            let Some(guid) = guid_arg(&guid) else { return Ok(false) };
            let (name, realm) = name.split_once('-').unwrap_or((&name, ""));
            if name.is_empty() {
                return Ok(false);
            }
            with(|p| {
                if p.by_guid.get(&guid).is_some_and(|e| e.live) {
                    return;
                }
                let of = |id: u8| if id <= MAX_ID { id } else { 0 };
                p.put(guid, Entry {
                    name: clean(name, NAME),
                    realm: clean(realm, REALM),
                    class: of(class),
                    race: of(race),
                    sex: if sex <= 1 { sex } else { 0 },
                    live: false,
                });
            });
            flush(false);
            Ok(true)
        })?,
    )?;
    let cache: mlua::Table = lua.load("C_PlayerCache = C_PlayerCache or {} return C_PlayerCache").call(())?;
    cache.set("IsEnabled", lua.create_function(|_, ()| Ok(with(|p| p.enabled)))?)?;
    cache.set(
        "SetEnabled",
        lua.create_function(|_, on: Value| {
            let on = match on {
                Value::Integer(n) => n != 0,
                Value::Number(n) => n != 0.0,
                Value::Nil | Value::Boolean(false) => false,
                Value::String(s) => s.to_string_lossy().trim().parse::<f64>().map_or(true, |n| n != 0.0),
                _ => true,
            };
            with(|p| {
                if p.enabled == on {
                    return;
                }
                p.enabled = on;
                if let Some(f) = p.settings() {
                    let _ = write(&f, &format!("PersistentNameCacheEnabled={}\n", u8::from(on)));
                }
                if on {
                    p.load();
                    p.dirty = true;
                }
            });
            Ok(())
        })?,
    )
}
