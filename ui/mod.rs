//! An addon's large, constant tables kept outside Lua memory. The addon lists data files in its
//! `.toc` (`## X-DataStore: db\units.lua, db\items.lua`); each is read as data ([`parse`]) where
//! the client would have run it, and the variable it assigns gets a table that builds a record
//! when it is asked for one. A file that is anything but one assignment of constants runs as
//! ever. An addon names no path to this mod and is given no way to read or write a file.

mod blob;
mod parse;
mod store;
#[cfg(test)]
mod tests;

use mlua::benilla_lua::Value as Raw;
use mlua::Lua;

use crate::script::Model;
use store::Stores;

/// The `.toc` line an addon lists its data files in.
const DIRECTIVE: &str = "X-DataStore";

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.set_app_data(Stores::default());
    let api = lua.create_table()?;
    api.raw_set("version", 1)?;
    store::install(lua, &api)?;
    lua.globals().set("DataStore", api)?;
    lua.load(include_str!("lua/datastore.lua"))
        .set_name("@datastore\\datastore.lua")
        .exec()?;
    if std::env::var_os("WOW_DATASTORE").is_some_and(|v| v == "0") {
        return Ok(());
    }
    if let Ok(mut hook) = crate::script::stdlib::OCTO_CHUNK_HOOK.write() {
        *hook = Some(take_file);
    }
    Ok(())
}

/// Whether the chunk `name` is a data file its own addon lists.
fn is_listed(lua: &Lua, name: &str) -> bool {
    let Some(rest) = name.strip_prefix("@Interface\\AddOns\\") else {
        return false;
    };
    let Some((addon, file)) = rest.split_once('\\') else {
        return false;
    };
    let Some(model) = lua.app_data_ref::<Model>() else {
        return false;
    };
    model
        .addons
        .iter()
        .filter(|a| a.name.eq_ignore_ascii_case(addon))
        .flat_map(|a| &a.directives)
        .filter(|(key, _)| key.eq_ignore_ascii_case(DIRECTIVE))
        .flat_map(|(_, files)| files.split(','))
        .any(|f| f.trim().replace('/', "\\").eq_ignore_ascii_case(file))
}

/// Take the file's data in place of running it; `false` leaves it to run.
fn take_file(lua: &Lua, src: &[u8], name: &str) -> bool {
    if !is_listed(lua, name) {
        return false;
    }
    match parse::file(src) {
        Ok((path, blob)) => store::assign(lua, &path, blob).unwrap_or(false),
        Err(why) => {
            eprintln!("datastore: {name} runs as a script: {why}");
            false
        }
    }
}

/// A key as a record's id: a whole number an `i32` holds.
fn id_of(key: Raw) -> Option<i32> {
    mlua::benilla_lua::table::num_to_int(key.as_num()?)
}
