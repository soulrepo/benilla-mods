//! ClassicAPI (<https://github.com/brues-code/ClassicAPI>): the later clients' API brought back to
//! 1.12. Built from what the installed addons actually call (`octo/octo survey`), not the whole
//! DLL. grom's benilla-octo `script/compat/classic_api/` is the reference.

use mlua::{Lua, Value};

use crate::script::Model;

/// The Lua half, run in this order once per in-game VM, after the stock surface.
const CHUNKS: &[(&str, &str)] = &[("timer.lua", include_str!("lua/timer.lua"))];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();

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
