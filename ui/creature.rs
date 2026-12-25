//! `C_CreatureInfo` (`GetRaceInfo`, `GetClassInfo`, `GetFactionInfo`) and the
//! `LOCALIZED_CLASS_NAMES_MALE`/`_FEMALE` tables, over the client's ChrRaces and ChrClasses
//! (OctoWoW's rows, its tenth race included). pfUI builds its locale tables from these.

use std::sync::OnceLock;

use mlua::{Lua, Value};

pub struct Race {
    pub id: u32,
    pub name: String,
    pub file: String,
    /// "Alliance" or "Horde", `None` for a race with no side.
    pub group: Option<&'static str>,
}

pub struct Class {
    pub id: u32,
    pub name: String,
    pub file: String,
}

static TABLES: OnceLock<(Vec<Race>, Vec<Class>)> = OnceLock::new();

/// Seat the rows (the mod's `app/mod.rs`); a second call is ignored.
pub fn set_tables(races: Vec<Race>, classes: Vec<Class>) {
    let _ = TABLES.set((races, classes));
}

pub fn has_race(id: u32) -> bool {
    TABLES.get().is_some_and(|t| t.0.iter().any(|r| r.id == id))
}

fn id_of(v: &Value) -> Option<u32> {
    match v {
        Value::Integer(i) => u32::try_from(*i).ok(),
        Value::Number(n) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as u32),
        _ => None,
    }
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let t: mlua::Table = match g.get::<Value>("C_CreatureInfo")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    // GetRaceInfo(id) -> { raceID, raceName, clientFileString }; nil past the last row, which
    // pfUI's walk from 1 relies on to stop.
    t.set(
        "GetRaceInfo",
        lua.create_function(|lua, id: Value| {
            let Some(r) = id_of(&id).and_then(|id| TABLES.get()?.0.iter().find(|r| r.id == id)) else {
                return Ok(None);
            };
            let out = lua.create_table()?;
            out.set("raceID", r.id)?;
            out.set("raceName", r.name.as_str())?;
            out.set("clientFileString", r.file.as_str())?;
            Ok(Some(out))
        })?,
    )?;
    t.set(
        "GetClassInfo",
        lua.create_function(|lua, id: Value| {
            let Some(c) = id_of(&id).and_then(|id| TABLES.get()?.1.iter().find(|c| c.id == id)) else {
                return Ok(None);
            };
            let out = lua.create_table()?;
            out.set("classID", c.id)?;
            out.set("className", c.name.as_str())?;
            out.set("classFile", c.file.as_str())?;
            Ok(Some(out))
        })?,
    )?;
    t.set(
        "GetFactionInfo",
        lua.create_function(|lua, id: Value| {
            let Some(group) = id_of(&id)
                .and_then(|id| TABLES.get()?.0.iter().find(|r| r.id == id))
                .and_then(|r| r.group)
            else {
                return Ok(None);
            };
            let out = lua.create_table()?;
            out.set("groupTag", group)?;
            out.set("name", group)?;
            Ok(Some(out))
        })?,
    )?;
    g.set("C_CreatureInfo", t)?;

    // LOCALIZED_CLASS_NAMES_MALE/_FEMALE: class file -> name. 1.12's ChrClasses has one name, so
    // both tables carry it.
    for name in ["LOCALIZED_CLASS_NAMES_MALE", "LOCALIZED_CLASS_NAMES_FEMALE"] {
        let names = lua.create_table()?;
        if let Some((_, classes)) = TABLES.get() {
            for c in classes {
                names.set(c.file.as_str(), c.name.as_str())?;
            }
        }
        g.set(name, names)?;
    }
    Ok(())
}
