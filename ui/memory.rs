//! `UpdateAddOnMemoryUsage` and `GetAddOnMemoryUsage` (`addons/MemoryUsage.cpp`, `gc/Tag.cpp`): the
//! Lua memory each addon's code made, every object at the size the 1.12 client gives it.
//!
//! Deviation: the DLL tags an object with the context word, which a function of the interface's own
//! leaves as its caller's; here it is the chunk whose code runs, so what an addon has FrameXML or
//! ClassicAPI's Lua half make is not the addon's.

use std::collections::HashMap;

use mlua::{Lua, Value};

use crate::script::addon::{addon_key, by_name, AddonKey};
use crate::script::taint::addon_of_chunk;
use crate::script::Model;

const USAGE: &str = "Usage: GetAddOnMemoryUsage(index or \"name\")";

/// Bytes by addon name, as of the last update.
#[derive(Default)]
struct Usage(HashMap<String, usize>);

/// The addon a source belongs to: its own path's, else that of the chunk that compiled it.
pub(super) fn owners(model: &Model, lua: &Lua) -> Vec<Option<String>> {
    let (names, parents) = lua.octo_heap(|heap| {
        let n = heap.sources.len() as u32;
        let names: Vec<Option<String>> =
            (0..n).map(|id| heap.source_name(id).map(|s| String::from_utf8_lossy(s).into_owned())).collect();
        (names, (0..n).map(|id| heap.source_parent(id)).collect::<Vec<_>>())
    });
    let own: Vec<Option<String>> =
        names.iter().map(|n| n.as_deref().and_then(|n| addon_of_chunk(model, n))).collect();
    let of = |id: usize| {
        let mut at = id;
        loop {
            if own[at].is_some() {
                return own[at].clone();
            }
            // A chunk of the interface's own is nobody's, whoever loaded it.
            if names[at].as_deref().is_some_and(|n| n.starts_with('@')) {
                return None;
            }
            at = parents[at]? as usize;
        }
    };
    (0..names.len()).map(of).collect()
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.set_app_data(Usage::default());
    let g = lua.globals();
    g.set(
        "UpdateAddOnMemoryUsage",
        lua.create_function(|lua, ()| {
            let owners = owners(&lua.app_data_ref::<Model>().expect("model app_data"), lua);
            let mut by_name: HashMap<String, usize> = HashMap::new();
            for (owner, bytes) in owners.into_iter().zip(lua.octo_heap(|heap| heap.octo_usage())) {
                if let Some(name) = owner {
                    *by_name.entry(name).or_default() += bytes;
                }
            }
            lua.app_data_mut::<Usage>().expect("set at install").0 = by_name;
            Ok(())
        })?,
    )?;
    g.set(
        "GetAddOnMemoryUsage",
        lua.create_function(|lua, key: Value| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let i = match addon_key(lua, &model, &key, USAGE)? {
                AddonKey::Index(i) => Some(i),
                AddonKey::Name(name) => by_name(&model, &name),
            };
            let usage = lua.app_data_ref::<Usage>().expect("set at install");
            let bytes = i.and_then(|i| usage.0.get(&model.addons[i].name)).copied().unwrap_or(0);
            Ok(bytes as f64 / 1024.0)
        })?,
    )
}
