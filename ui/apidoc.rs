//! `C_APIDocumentation` (`api/Documentation.cpp`): the original's own descriptors in Blizzard's
//! `APIDocumentation` table shape. `apidoc.txt` is written by `tools/apidoc.py` from the original's
//! source, one line per system: name, namespace, table. A table is built when it is asked for.

use mlua::{Lua, Table, Value};

fn systems() -> impl Iterator<Item = [&'static str; 3]> {
    include_str!("apidoc.txt").lines().filter_map(|line| {
        let mut parts = line.splitn(3, '\t');
        Some([parts.next()?, parts.next()?, parts.next()?])
    })
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let t = lua.create_table()?;
    t.set(
        "GetSystems",
        lua.create_function(|lua, ()| lua.create_sequence_from(systems().map(|[name, ..]| name)))?,
    )?;
    t.set(
        "GetSystem",
        lua.create_function(|lua, query: Value| {
            let query = match &query {
                Value::String(s) => s.to_string_lossy(),
                Value::Integer(_) | Value::Number(_) => query.to_string()?,
                _ => {
                    let usage = "Usage: C_APIDocumentation.GetSystem(name)";
                    return Err(mlua::Error::RuntimeError(usage.into()));
                }
            };
            let found = systems().find(|[name, namespace, _]| {
                name.eq_ignore_ascii_case(&query)
                    || !namespace.is_empty() && namespace.eq_ignore_ascii_case(&query)
            });
            found
                .map(|[name, _, table]| {
                    lua.load(format!("return {table}")).set_name(name).eval::<Table>()
                })
                .transpose()
        })?,
    )?;
    lua.globals().set("C_APIDocumentation", t)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_system_loads() {
        let s = crate::script::UiScript::new().unwrap();
        s.run(
            "local all = C_APIDocumentation.GetSystems() \
             assert(table.getn(all) > 150) \
             for _, name in ipairs(all) do \
                 local t = C_APIDocumentation.GetSystem(name) \
                 assert(t.Name == name and t.Functions and t.Events and t.Tables, name) \
             end \
             assert(C_APIDocumentation.GetSystem('c_spell').Name == 'Spell') \
             assert(C_APIDocumentation.GetSystem('nope') == nil)",
        )
        .unwrap();
    }
}
