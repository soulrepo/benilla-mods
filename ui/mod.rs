//! benilla-octo's own changes that leave the 1.12.1 client's behaviour: each has a CVar, declared
//! here, whose default is 1.12.1's behaviour. The app half reads them.

use mlua::Lua;

use crate::script::Model;

/// Every tweak's CVar and its default, 1.12.1's behaviour.
const CVARS: &[(&str, &str)] = &[
    // Milliseconds of a frame the server's packets may take, 0 without limit (`app/packets.rs`).
    ("tweakPacketBudget", "0"),
];

/// Declares the CVars, outside the 30 `RegisterCVar` leaves to addons.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let before = lua.app_data_ref::<Model>().expect("model").cvar_lua_created;
    let register = lua.globals().get::<mlua::Function>("RegisterCVar")?;
    for &(name, default) in CVARS {
        register.call::<()>((name, default))?;
    }
    lua.app_data_mut::<Model>().expect("model").cvar_lua_created = before;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tweak_is_off_until_the_console_sets_it_and_takes_none_of_the_addons_cvars() {
        let mut s = crate::script::UiScript::new().unwrap();
        s.run("assert(GetCVar('tweakPacketBudget') == '0')").unwrap();
        s.run("ConsoleExec('tweakPacketBudget 4') assert(GetCVar('tweakPacketBudget') == '4')").unwrap();
        assert_eq!(s.cvar_lua_created(), 0);
    }
}
