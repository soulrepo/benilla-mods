//! `C_FriendList`'s friend readers and notes (`friendlist/GetFriendInfo.cpp`, `SetNotes.cpp`,
//! `Notes.cpp`). 1.12's server keeps no friend notes, so they live in a file of the character's
//! own, keyed by guid.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use mlua::{Lua, Table, Value};

use crate::script::social::FriendInfo;
use crate::script::social_read::{read_live, SocialAnswer, SocialRead};

/// The listed friends beside [`SocialRead::Friend`]'s rows.
pub struct FriendsNow;

/// [`FriendsNow`]'s answer.
#[derive(Clone, Debug, Default)]
pub struct FriendsLive {
    /// The character's notes file; `None` before there is a character.
    pub notes: Option<PathBuf>,
    /// Each listed friend's guid and class token, in slot order.
    pub friends: Vec<(u64, Option<String>)>,
}

impl crate::script::live::LiveQuery for FriendsNow {
    type Answer = FriendsLive;
}

/// `MAX_NOTE_LEN`, in bytes.
const MAX_NOTE: usize = 128;

/// The notes of one file: guid to `(name, note)`.
#[derive(Default)]
struct Notes {
    path: PathBuf,
    by_guid: BTreeMap<u64, (Vec<u8>, Vec<u8>)>,
}

static NOTES: Mutex<Option<Notes>> = Mutex::new(None);

/// One line's worth: no tab or line break, no space at the end.
fn sanitize(s: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = s.iter().map(|&c| if matches!(c, b'\r' | b'\n' | b'\t') { b' ' } else { c }).collect();
    while out.last() == Some(&b' ') {
        out.pop();
    }
    out
}

/// A row, `0xGUID<tab>name<tab>note`; `None` for a comment or anything else.
fn parse_row(line: &[u8]) -> Option<(u64, (Vec<u8>, Vec<u8>))> {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if line.first() == Some(&b'#') {
        return None;
    }
    let mut cells = line.splitn(3, |&c| c == b'\t');
    let guid = std::str::from_utf8(cells.next()?).ok()?.trim_start();
    let guid = u64::from_str_radix(guid.strip_prefix("0x").or_else(|| guid.strip_prefix("0X"))?, 16).ok()?;
    let (name, note) = (cells.next()?, cells.next()?);
    (guid != 0 && !note.is_empty()).then(|| (guid, (name.to_vec(), note[..note.len().min(MAX_NOTE)].to_vec())))
}

impl Notes {
    fn load(path: PathBuf) -> Self {
        let text = std::fs::read(&path).unwrap_or_default();
        Self { by_guid: text.split(|&c| c == b'\n').filter_map(parse_row).collect(), path }
    }

    fn text(&self) -> Vec<u8> {
        let mut out = b"# ClassicAPI Friend Notes v1\n\
            # <0xGUID>\\t<name>\\t<note>  (per-character, GUID-keyed)\n"
            .to_vec();
        for (guid, (name, note)) in &self.by_guid {
            out.extend_from_slice(format!("0x{guid:016X}\t").as_bytes());
            out.extend_from_slice(name);
            out.push(b'\t');
            out.extend_from_slice(note);
            out.push(b'\n');
        }
        out
    }

    fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("txt.tmp");
        std::fs::write(&tmp, self.text())?;
        std::fs::rename(&tmp, &self.path)
    }

    /// `Notes::Set`: an empty note clears. Whether anything was set or cleared.
    fn set(&mut self, guid: u64, name: &[u8], note: &[u8]) -> bool {
        let mut note = sanitize(note);
        note.truncate(MAX_NOTE);
        if note.is_empty() {
            self.by_guid.remove(&guid).is_some()
        } else {
            self.by_guid.insert(guid, (sanitize(name), note));
            true
        }
    }
}

/// Run `f` on the notes of the file at `path`, read again when the character changed.
fn with_notes<T>(path: PathBuf, f: impl FnOnce(&mut Notes) -> T) -> T {
    let mut held = NOTES.lock().unwrap_or_else(|e| e.into_inner());
    if held.as_ref().is_none_or(|n| n.path != path) {
        *held = Some(Notes::load(path));
    }
    f(held.as_mut().expect("just set"))
}

fn friend(lua: &Lua, slot: usize) -> Option<FriendInfo> {
    match read_live(lua, SocialRead::Friend(slot as u32 + 1))? {
        SocialAnswer::Friend(f) => f,
        _ => None,
    }
}

/// The slot of the friend with that name in any case.
fn slot_by_name(lua: &Lua, live: &FriendsLive, name: &str) -> Option<usize> {
    if name.is_empty() {
        return None;
    }
    (0..live.friends.len()).find(|&i| {
        friend(lua, i).and_then(|f| f.name).is_some_and(|n| n.eq_ignore_ascii_case(name))
    })
}

/// `PushFriendInfo`: an unresolved string is left out.
fn info(lua: &Lua, live: &FriendsLive, slot: usize) -> mlua::Result<Option<Table>> {
    let (Some(f), Some((guid, token))) = (friend(lua, slot), live.friends.get(slot)) else {
        return Ok(None);
    };
    let t = lua.create_table()?;
    t.set("name", f.name.as_deref().unwrap_or(""))?;
    t.set("connected", f.online)?;
    t.set("level", f.level)?;
    t.set("className", f.class.as_deref())?;
    t.set("classFilename", token.as_deref())?;
    t.set("area", f.area.as_deref())?;
    t.set("guid", super::auras::guid_string(*guid))?;
    if let Some(path) = live.notes.clone() {
        if let Some(note) = with_notes(path, |n| n.by_guid.get(guid).map(|(_, note)| note.clone())) {
            t.set("notes", lua.create_string(note)?)?;
        }
    }
    t.set("afk", f.online && f.flags & 2 != 0)?;
    t.set("dnd", f.online && f.flags & 4 != 0)?;
    t.set("mobile", false)?;
    t.set("referAFriend", false)?;
    t.set("rafLinkType", 0)?;
    Ok(Some(t))
}

/// `ApplyNote`: the note stored, then `FRIENDLIST_UPDATE` when that changed anything.
fn apply(lua: &Lua, live: FriendsLive, slot: Option<usize>, note: &Value) -> mlua::Result<()> {
    let Some((slot, path)) = slot.zip(live.notes) else { return Ok(()) };
    let Some(&(guid, _)) = live.friends.get(slot) else { return Ok(()) };
    let name = friend(lua, slot).and_then(|f| f.name).unwrap_or_default();
    let note = lua.coerce_string(note.clone())?.map(|s| s.as_bytes().to_vec()).unwrap_or_default();
    let changed = with_notes(path, |n| {
        let changed = n.set(guid, name.as_bytes(), &note);
        if changed {
            if let Err(e) = n.save() {
                eprintln!("classicapi: friend notes: {e}");
            }
        }
        changed
    });
    if changed {
        crate::script::tick::fire_event_into(lua, "FRIENDLIST_UPDATE", vec![]);
    }
    Ok(())
}

fn live(lua: &Lua) -> FriendsLive {
    crate::script::live::ask(lua, &FriendsNow).unwrap_or_default()
}

/// A 1-based index argument as a slot, `None` outside the list.
fn slot_arg(lua: &Lua, index: Value, live: &FriendsLive) -> Option<usize> {
    let n = crate::script::binding_abi::is_number(lua, index)?.trunc();
    (n >= 1.0 && n <= live.friends.len() as f64).then(|| n as usize - 1)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let c: Table = match lua.globals().get::<Value>("C_FriendList")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    c.set("GetNumFriends", lua.create_function(|lua, ()| Ok(live(lua).friends.len()))?)?;
    c.set(
        "GetNumOnlineFriends",
        lua.create_function(|lua, ()| {
            Ok((0..live(lua).friends.len()).filter(|&i| friend(lua, i).is_some_and(|f| f.online)).count())
        })?,
    )?;
    c.set(
        "GetFriendInfoByIndex",
        lua.create_function(|lua, index: Value| {
            let live = live(lua);
            slot_arg(lua, index, &live).map_or(Ok(None), |slot| info(lua, &live, slot))
        })?,
    )?;
    c.set(
        "GetFriendInfo",
        lua.create_function(|lua, name: Value| {
            let Some(name) = lua.coerce_string(name)? else { return Ok(None) };
            let live = live(lua);
            slot_by_name(lua, &live, &name.to_string_lossy()).map_or(Ok(None), |slot| info(lua, &live, slot))
        })?,
    )?;
    c.set(
        "SetFriendNotes",
        lua.create_function(|lua, (name, note): (Value, Value)| {
            let Some(name) = lua.coerce_string(name)? else { return Ok(()) };
            let live = live(lua);
            let slot = slot_by_name(lua, &live, &name.to_string_lossy());
            apply(lua, live, slot, &note)
        })?,
    )?;
    c.set(
        "SetFriendNotesByIndex",
        lua.create_function(|lua, (index, note): (Value, Value)| {
            let live = live(lua);
            let slot = slot_arg(lua, index, &live);
            apply(lua, live, slot, &note)
        })?,
    )?;
    lua.globals().set("C_FriendList", c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_one_line_of_at_most_128_bytes_and_an_empty_one_clears() {
        let mut n = Notes::default();
        assert!(!n.set(7, b"Bob", b"  "), "nothing to clear");
        assert!(n.set(7, b"Bob", b"tank\tand\nhealer  "));
        assert_eq!(n.by_guid[&7].1, b"tank and healer");
        assert!(n.set(7, b"Bob", &[b'x'; 200]));
        assert_eq!(n.by_guid[&7].1.len(), 128);
        assert!(n.set(7, b"Bob", b""));
        assert!(n.by_guid.is_empty());
    }

    #[test]
    fn the_file_reads_back_as_written() {
        let mut n = Notes::default();
        n.set(0x2A, b"Bob", b"good tank");
        n.set(0xF1_0000_0001, b"Ann", b"mage");
        let text = n.text();
        assert!(text.starts_with(b"# ClassicAPI Friend Notes v1\n"));
        let read: BTreeMap<_, _> = text.split(|&c| c == b'\n').filter_map(parse_row).collect();
        assert_eq!(read, n.by_guid);
        assert_eq!(parse_row(b"0x0000000000000000\tBob\tnote"), None);
        assert_eq!(parse_row(b"0x000000000000002A\tBob"), None);
        assert_eq!(parse_row(b"0x000000000000002A\tBob\t"), None);
    }
}
