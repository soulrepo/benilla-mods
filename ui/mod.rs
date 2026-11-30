//! ClassicAPI (<https://github.com/brues-code/ClassicAPI>): the later clients' API brought back to
//! 1.12. Built from what the installed addons actually call (`octo/octo survey`), not the whole
//! DLL. grom's benilla-octo `script/compat/classic_api/` is the reference.

pub mod spell;

use mlua::{Lua, Value};

use crate::script::Model;

/// The Lua half, run in this order once per in-game VM, after the stock surface.
const CHUNKS: &[(&str, &str)] = &[
    ("lua51.lua", include_str!("lua/lua51.lua")),
    ("timer.lua", include_str!("lua/timer.lua")),
    ("unit.lua", include_str!("lua/unit.lua")),
    ("attributes.lua", include_str!("lua/attributes.lua")),
];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    spell::install(lua)?;

    // The two globals this mod's parser patch compiles 5.1 syntax into (patches/0001).
    // `#e`: a string's length, else the table's size as 1.12 counts it.
    lua.load(
        "function __benilla_len(v) \
             if type(v) == 'string' then return string.len(v) end \
             return table.getn(v) \
         end",
    )
    .set_name("@ClassicAPI\\len")
    .exec()?;
    // `...` in a file's main chunk: the addon's folder name and its private table, the pair a
    // later client hands each file of an addon. Outside an addon's load, nothing.
    let private: mlua::Table = lua.create_table()?;
    g.set(
        "__benilla_dots",
        lua.create_function(move |lua, ()| {
            let name = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let name = model.exec_context.borrow().clone();
                name
            };
            let Some(name) = name else {
                return Ok(mlua::MultiValue::new());
            };
            let table: mlua::Table = match private.raw_get::<Value>(name.as_str())? {
                Value::Table(t) => t,
                _ => {
                    let t = lua.create_table()?;
                    private.raw_set(name.as_str(), t.clone())?;
                    t
                }
            };
            Ok(mlua::MultiValue::from_vec(vec![
                Value::String(lua.create_string(&name)?),
                Value::Table(table),
            ]))
        })?,
    )?;

    // UnitGUID(unit): the unit's guid as "0x" and 16 hex digits, nil for nobody. An unknown token
    // raises as every unit function does.
    g.set(
        "UnitGUID",
        lua.create_function(|lua, token: Value| {
            let Some(token) = crate::script::binding_abi::optional_string(lua, &token) else {
                return Ok(None);
            };
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(crate::script::unit::guid_of(lua, &model, &token)?.map(|g| format!("0x{g:016X}")))
        })?,
    )?;

    for (name, src) in CHUNKS {
        lua.load(*src).set_name(format!("@ClassicAPI\\{name}")).exec()?;
    }
    Ok(())
}
