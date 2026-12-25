//! Script profiling (`profile/Cpu.cpp`, `ScriptTime.cpp`, `FrameTime.cpp`), the addon profiler
//! (`profile/AddOnProfilerApi.cpp`), load errors (`addons/LoadError.cpp`), the switch of positional
//! handler arguments (`frame/ScriptArgs.cpp`) and `SetPortraitTextureFromCreatureDisplayID`
//! (`model/Portrait.cpp`). The Lua half is `ui/lua/last2.lua`.

use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

use mlua::{Function, Lua, Table, Value};

use crate::script::addon::{addon_key, by_name, AddonKey};
use crate::script::event::OCTO_MODERN_ARGS;
use crate::script::live::{ask, LiveQuery};
use crate::script::{Model, REG_SCRIPTS};

/// Whether a creature display has a model.
pub struct DisplayKnown(pub u32);
impl LiveQuery for DisplayKnown {
    type Answer = bool;
}

/// Own nanoseconds by addon, as of the last `UpdateAddOnCPUUsage`.
#[derive(Default)]
struct AddonTime(HashMap<String, u64>);

fn ms(ns: u64) -> f64 {
    ns as f64 / 1e6
}

/// The addon an argument names, by index or name; `None` for one there is not.
fn addon_of(lua: &Lua, key: &Value, usage: &'static str) -> mlua::Result<Option<String>> {
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    let i = match addon_key(lua, &model, key, usage)? {
        AddonKey::Index(i) => Some(i),
        AddonKey::Name(name) => by_name(&model, &name),
    };
    Ok(i.map(|i| model.addons[i].name.clone()))
}

/// The counts of a frame's handlers, and its children's.
fn frame_time(lua: &Lua, id: u32, children: bool, sum: &mut (u64, u32)) -> mlua::Result<()> {
    let scripts: Table = lua.named_registry_value(REG_SCRIPTS)?;
    if let Value::Table(own) = scripts.get::<Value>(id)? {
        for pair in own.pairs::<Value, Value>() {
            if let (_, Value::Function(f)) = pair? {
                let (_, total, calls) = lua.octo_cpu_of(&f);
                sum.0 += total;
                sum.1 = sum.1.wrapping_add(calls);
            }
        }
    }
    if children {
        let ids: Vec<u32> = {
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            let kids = model.id_to_frame.get(&id).and_then(|h| model.arena.frame(*h)).map(|f| f.children.clone());
            kids.into_iter().flatten().map(|h| model.frame_id(h)).collect()
        };
        for id in ids {
            frame_time(lua, id, true, sum)?;
        }
    }
    Ok(())
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    lua.set_app_data(AddonTime::default());
    let g = lua.globals();
    // __classicapi_script_profile(on)
    g.set(
        "__classicapi_script_profile",
        lua.create_function(|lua, on: bool| {
            lua.octo_set_cpu(on);
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            model.octo_prof.script = on;
            model.octo_prof.reset_script();
            Ok(())
        })?,
    )?;
    // __classicapi_function_time(f, withCalled) -> ms, calls
    g.set(
        "__classicapi_function_time",
        lua.create_function(|lua, (f, with): (Function, bool)| {
            let (own, total, calls) = lua.octo_cpu_of(&f);
            Ok((ms(if with { total } else { own }), calls))
        })?,
    )?;
    // __classicapi_frame_time(frame, children) -> ms, calls
    g.set(
        "__classicapi_frame_time",
        lua.create_function(|lua, (frame, children): (Table, bool)| {
            let h = crate::script::object::frame_handle_of(lua, &frame)?;
            let id = lua.app_data_mut::<Model>().expect("model app_data").frame_id(h);
            let mut sum = (0, 0);
            frame_time(lua, id, children, &mut sum)?;
            Ok((ms(sum.0), sum.1))
        })?,
    )?;
    g.set(
        "UpdateAddOnCPUUsage",
        lua.create_function(|lua, ()| {
            let times = lua.octo_cpu_by_source();
            if times.is_empty() {
                return Ok(());
            }
            let owners =
                super::memory::owners(&lua.app_data_ref::<Model>().expect("model app_data"), lua);
            let mut by_name: HashMap<String, u64> = HashMap::new();
            for (source, ns) in times {
                if let Some(Some(name)) = owners.get(source as usize) {
                    *by_name.entry(name.clone()).or_default() += ns;
                }
            }
            lua.app_data_mut::<AddonTime>().expect("set at install").0 = by_name;
            Ok(())
        })?,
    )?;
    g.set(
        "GetAddOnCPUUsage",
        lua.create_function(|lua, key: Value| {
            let name = addon_of(lua, &key, "Usage: GetAddOnCPUUsage(index or \"name\")")?;
            let times = lua.app_data_ref::<AddonTime>().expect("set at install");
            Ok(ms(name.and_then(|n| times.0.get(&n).copied()).unwrap_or(0)))
        })?,
    )?;
    g.set(
        "ResetCPUUsage",
        lua.create_function(|lua, ()| {
            lua.octo_cpu_reset();
            lua.app_data_mut::<AddonTime>().expect("set at install").0.clear();
            lua.app_data_mut::<Model>().expect("model app_data").octo_prof.reset_script();
            Ok(())
        })?,
    )?;
    // __classicapi_script_time() -> ms in handlers, ms in event handlers, events told
    g.set(
        "__classicapi_script_time",
        lua.create_function(|lua, ()| {
            Ok(lua.app_data_ref::<Model>().expect("model app_data").octo_prof.script_time())
        })?,
    )?;
    // __classicapi_prof_tick(elapsed, encounter): a frame ended
    g.set(
        "__classicapi_prof_tick",
        lua.create_function(|lua, (elapsed, encounter): (f64, bool)| {
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            model.octo_prof.tick((elapsed.max(0.0) * 1e9) as u64, encounter);
            Ok(())
        })?,
    )?;
    // __classicapi_prof(which, metric [, name or k])
    g.set(
        "__classicapi_prof",
        lua.create_function(|lua, (which, metric, name): (String, usize, Value)| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let prof = &model.octo_prof;
            Ok(match which.as_str() {
                "application" => prof.application(metric),
                "overall" => prof.overall(metric),
                _ => prof.addon(&lua.coerce_string(name)?.map_or(String::new(), |s| s.to_string_lossy()), metric),
            })
        })?,
    )?;
    g.set(
        "__classicapi_prof_top",
        lua.create_function(|lua, (metric, k): (usize, i32)| {
            let top = lua.app_data_ref::<Model>().expect("model app_data").octo_prof.top(metric, k);
            let out = lua.create_table()?;
            for (i, (name, value)) in top.into_iter().enumerate() {
                let row = lua.create_table()?;
                row.raw_set("addOnName", name)?;
                row.raw_set("metricValue", value)?;
                out.raw_set(i + 1, row)?;
            }
            Ok(out)
        })?,
    )?;
    // __classicapi_prof_owner() -> who a callback made now belongs to; 0 for nobody
    g.set(
        "__classicapi_prof_owner",
        lua.create_function(|lua, ()| {
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            let loading = model.exec_context.get_mut().clone();
            Ok(model.octo_prof.owner(loading.as_deref()))
        })?,
    )?;
    // __classicapi_prof_run(owner, f): f(), its time the owner's
    g.set(
        "__classicapi_prof_run",
        lua.create_function(|lua, (owner, f): (u16, Function)| {
            let timed = {
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                model.exec_context.get_mut().is_none() && model.octo_prof.begin(owner)
            };
            let from = Instant::now();
            let r = f.call::<()>(());
            if timed {
                let ns = from.elapsed().as_nanos() as u64;
                lua.app_data_mut::<Model>().expect("model app_data").octo_prof.finish(ns);
            }
            r
        })?,
    )?;
    // __classicapi_load_error(addon), __classicapi_default_enabled(addon)
    g.set(
        "__classicapi_load_error",
        lua.create_function(|lua, key: Value| {
            let name = addon_of(lua, &key, "Usage: local hadError = C_AddOns.DoesAddOnHaveLoadError(name)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(name.is_some_and(|n| model.octo_prof.failed.contains(&n)))
        })?,
    )?;
    g.set(
        "__classicapi_default_enabled",
        lua.create_function(|lua, key: Value| {
            let name =
                addon_of(lua, &key, "Usage: local defaultEnabled = C_AddOns.IsAddOnDefaultEnabled(name)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(name.is_some_and(|n| model.addons.iter().any(|a| a.name == n && a.default_state)))
        })?,
    )?;
    // __classicapi_table_allowed(addon) -> name, when it is loaded and lets others have its table
    g.set(
        "__classicapi_table_allowed",
        lua.create_function(|lua, key: Value| {
            let name = addon_of(lua, &key, "Usage: local table = C_AddOns.GetAddOnLocalTable(name)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(name.filter(|n| {
                model.addons.iter().any(|a| {
                    a.name == *n
                        && a.loaded
                        && a.directives.iter().any(|(k, v)| {
                            k.eq_ignore_ascii_case("AllowAddOnTableAccess")
                                && v.trim().parse::<i64>().is_ok_and(|v| v != 0)
                        })
                })
            }))
        })?,
    )?;
    g.set(
        "SetModernScriptArgs",
        lua.create_function(|_, on: Value| {
            let on = !matches!(on, Value::Nil | Value::Boolean(false));
            OCTO_MODERN_ARGS.store(on, Relaxed);
            Ok(on)
        })?,
    )?;
    g.set("GetModernScriptArgs", lua.create_function(|_, ()| Ok(OCTO_MODERN_ARGS.load(Relaxed)))?)?;
    g.set(
        "SetPortraitTextureFromCreatureDisplayID",
        lua.create_function(|lua, (texture, display): (Value, Value)| {
            let rh = crate::script::region::this_texture(lua, &texture)?;
            let Some(display) = lua.coerce_number(display)? else {
                return Err(mlua::Error::runtime(
                    "Usage: SetPortraitTextureFromCreatureDisplayID(texture, displayID)",
                ));
            };
            let display = display as u32;
            // No model: the texture keeps what it shows.
            if ask(lua, &DisplayKnown(display)) != Some(true) {
                return Ok(());
            }
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            crate::script::region::octo_portrait(&mut model, rh, format!("display:{display}"));
            Ok(())
        })?,
    )
}
