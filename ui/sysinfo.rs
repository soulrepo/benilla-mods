//! The 1.24 natives with no game state of their own to port: `ProxyUtil.CreateProxyMixin`
//! (`src/sharedxml/ProxyUtil.cpp`), `mapvalues` (`src/baselib/MapValues.cpp`),
//! `C_Minimap.GetViewRadius` (`src/minimap/View.cpp`), `GetFonts` and the font lookup behind
//! `GetFontInfo` (`src/font/Info.cpp`), the monitor list (`src/screen/Monitor.cpp`) and the
//! player-data probes of `C_PlayerInfo` (`src/player/Info.cpp`).

use std::sync::Mutex;

use mlua::{Function, Lua, MultiValue, Table, Value};

use crate::script::Model;

/// The monitors as the app last saw them: name, width, height, primary.
pub static MONITORS: Mutex<Vec<(String, u32, u32, bool)>> = Mutex::new(Vec::new());

/// Player guids `C_PlayerInfo.RequestLoadPlayerDataByGUID` asked for, each with how many
/// requests wait on it: the app asks the name cache and owes one `PLAYER_DATA_LOAD_RESULT` per
/// request.
pub static PLAYER_WANT: Mutex<Vec<(u64, u32)>> = Mutex::new(Vec::new());

/// Whether the name cache holds a player: never asks.
pub struct PlayerCachedNow(pub u64);

impl crate::script::live::LiveQuery for PlayerCachedNow {
    type Answer = bool;
}

/// `Guid::Parse` for a player guid: `0x` and up to 16 hex digits.
fn parse_guid(v: &Value) -> Option<u64> {
    let Value::String(s) = v else { return None };
    let s = s.to_str().ok()?;
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    if hex.is_empty() || hex.len() > 16 {
        return None;
    }
    u64::from_str_radix(hex, 16).ok()
}

/// `LoadId`: a player guid's load id is the guid itself (its high dword 0), else 0.
fn load_id(v: &Value) -> u64 {
    parse_guid(v).filter(|&g| g != 0 && g >> 32 == 0).unwrap_or(0)
}

/// The monitor list as `Build` makes it: slot 0 the primary's copy, then each monitor, with
/// "Generic PnP Monitor" unnamed and repeated names suffixed " [n]".
fn monitor_list() -> (Vec<(u32, u32, bool, String)>, Vec<String>) {
    let monitors = MONITORS.lock().map(|m| m.clone()).unwrap_or_default();
    let mut records = vec![(0, 0, false, String::new())];
    records.extend(monitors.into_iter().map(|(name, w, h, p)| (w, h, p, name)));
    let count = records.len();
    let mut names = vec![String::new(); count];
    for i in 1..count {
        if records[i].3 != "Generic PnP Monitor" {
            names[i] = records[i].3.clone();
        }
    }
    records[0] = records.iter().skip(1).find(|r| r.2).cloned().unwrap_or((0, 0, false, String::new()));
    for outer in 1..=count {
        let first = outer - 1;
        let mut n = 0;
        for other in outer..count {
            if names[first].is_empty() || records[first].3 != records[other].3 {
                continue;
            }
            if n == 0 {
                n = 1;
                names[first].push_str(" [1]");
            }
            n += 1;
            names[other].push_str(&format!(" [{n}]"));
        }
    }
    (records, names)
}

/// The record index for a Lua index argument (`(int)value - 1`), `None` when it is not a number.
fn index_arg(v: &Value) -> Option<usize> {
    let n = match v {
        Value::Integer(i) => *i as f64,
        Value::Number(n) => *n,
        Value::String(s) => s.to_str().ok()?.trim().parse().ok()?,
        _ => return None,
    };
    usize::try_from(n as i64 - 1).ok()
}

pub fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();

    // ProxyUtil.CreateProxyMixin(proxyCollection, privateMixin, funcs): a wrapper per name that
    // swaps self for proxyCollection:ToPrivate(self) and passes the rest at their exact count.
    let proxy: Table = match g.get::<Value>("ProxyUtil")? {
        Value::Table(t) => t,
        _ => {
            let t = lua.create_table()?;
            g.set("ProxyUtil", t.clone())?;
            t
        }
    };
    proxy.set(
        "CreateProxyMixin",
        lua.create_function(|lua, (pc, private, funcs): (Value, Value, Value)| {
            let Value::Table(funcs) = funcs else {
                return Err(mlua::Error::runtime(format!(
                    "bad argument #1 to `ipairs' (table expected, got {})",
                    funcs.type_name()
                )));
            };
            let mixin = lua.create_table()?;
            for i in 1.. {
                let name: Value = funcs.raw_get(i)?;
                if name.is_nil() {
                    break;
                }
                let func: Value = match &private {
                    Value::Table(t) => t.get(name.clone())?,
                    _ => Value::Nil,
                };
                let pc = pc.clone();
                let wrapper = lua.create_function(move |_, mut args: MultiValue| {
                    let this = args.pop_front().unwrap_or(Value::Nil);
                    let to_private: Function = match &pc {
                        Value::Table(t) => t.get("ToPrivate")?,
                        _ => return Err(mlua::Error::runtime("attempt to index a nil value")),
                    };
                    let private: Value = to_private.call((pc.clone(), this))?;
                    args.push_front(private);
                    match &func {
                        Value::Function(f) => f.call::<MultiValue>(args),
                        _ => Err(mlua::Error::runtime("attempt to call a nil value")),
                    }
                })?;
                mixin.set(name, wrapper)?;
            }
            Ok(mixin)
        })?,
    )?;

    // mapvalues(func, ...): each value replaced by func's first result.
    g.set(
        "mapvalues",
        lua.create_function(|_, mut args: MultiValue| {
            let func = match args.pop_front() {
                Some(Value::Function(f)) => f,
                other => {
                    return Err(mlua::Error::runtime(format!(
                        "bad argument #1 to `mapvalues' (function expected, got {})",
                        other.map_or("no value", |v| v.type_name())
                    )))
                }
            };
            let mut out = MultiValue::new();
            for v in args {
                let r: MultiValue = func.call(v)?;
                out.push_back(r.into_iter().next().unwrap_or(Value::Nil));
            }
            Ok(out)
        })?,
    )?;

    // C_Minimap.GetViewRadius(): the minimap's zoom radius in yards, indoors or out.
    let minimap: Table = match g.get::<Value>("C_Minimap")? {
        Value::Table(t) => t,
        _ => {
            let t = lua.create_table()?;
            g.set("C_Minimap", t.clone())?;
            t
        }
    };
    minimap.set(
        "GetViewRadius",
        lua.create_function(|lua, ()| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(f64::from(model.minimap.radius_yd()))
        })?,
    )?;

    // GetFonts(): the named fonts, or nil when there are none.
    g.set(
        "GetFonts",
        lua.create_function(|lua, ()| {
            let names: Vec<String> = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                model.fonts.named_fonts().map(|(_, n)| n.to_string()).collect()
            };
            if names.is_empty() {
                return Ok(Value::Nil);
            }
            Ok(Value::Table(lua.create_sequence_from(names)?))
        })?,
    )?;
    // __classicapi_font(name) -> the named font's object, or nil.
    g.set(
        "__classicapi_font",
        lua.create_function(|lua, name: String| {
            let id = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                model.fonts.id(&name)
            };
            match id {
                Some(id) => Ok(Value::Table(crate::script::font::wrapper(lua, id)?)),
                None => Ok(Value::Nil),
            }
        })?,
    )?;

    // GetMonitorCount() / GetMonitorName(index) / GetMonitorAspectRatio(index).
    g.set(
        "GetMonitorCount",
        lua.create_function(|_, ()| Ok(monitor_list().0.len() as f64))?,
    )?;
    g.set(
        "GetMonitorName",
        lua.create_function(|lua, v: Value| {
            // Not a number: no values. A number below 1 wraps past every record, as the unsigned
            // index does.
            if !matches!(v, Value::Integer(_) | Value::Number(_)) {
                return Ok(MultiValue::new());
            }
            let index = index_arg(&v).unwrap_or(usize::MAX);
            let (records, names) = monitor_list();
            let name = names
                .get(index)
                .filter(|n| index <= records.len() && !n.is_empty())
                .map(|n| n.chars().take(0x7f).collect::<String>());
            Ok(MultiValue::from_vec(vec![
                match name {
                    Some(n) => Value::String(lua.create_string(&n)?),
                    None => Value::Nil,
                },
                Value::Boolean(records.get(index).is_some_and(|r| r.2)),
            ]))
        })?,
    )?;
    g.set(
        "GetMonitorAspectRatio",
        lua.create_function(|_, v: Value| {
            let index = index_arg(&v).unwrap_or(0);
            let (records, _) = monitor_list();
            let (w, h) = records.get(index).map_or((0, 0), |r| (r.0, r.1));
            let (w, h) = (w as u16, h as u16);
            Ok(if h != 0 { f64::from(f32::from(w) / f32::from(h)) } else { 1.0 })
        })?,
    )?;

    // C_PlayerInfo.IsPlayerDataCachedByGUID(guid) / RequestLoadPlayerDataByGUID(guid).
    let player_info: Table = match g.get::<Value>("C_PlayerInfo")? {
        Value::Table(t) => t,
        _ => {
            let t = lua.create_table()?;
            g.set("C_PlayerInfo", t.clone())?;
            t
        }
    };
    player_info.set(
        "IsPlayerDataCachedByGUID",
        lua.create_function(|lua, v: Value| {
            let id = load_id(&v);
            Ok(id != 0 && crate::script::live::ask(lua, &PlayerCachedNow(id)).unwrap_or(false))
        })?,
    )?;
    // __classicapi_player_request(guid): the same, owing no event.
    g.set(
        "__classicapi_player_request",
        lua.create_function(|lua, v: Value| {
            let id = load_id(&v);
            if id == 0 || crate::script::live::ask(lua, &PlayerCachedNow(id)) != Some(false) {
                return Ok(());
            }
            if let Ok(mut w) = PLAYER_WANT.lock() {
                if !w.iter().any(|e| e.0 == id) {
                    w.push((id, 0));
                }
            }
            Ok(())
        })?,
    )?;
    player_info.set(
        "RequestLoadPlayerDataByGUID",
        lua.create_function(|_, v: Value| {
            let id = load_id(&v);
            if id == 0 {
                return Ok(false);
            }
            if let Ok(mut w) = PLAYER_WANT.lock() {
                match w.iter_mut().find(|e| e.0 == id) {
                    Some(e) => e.1 += 1,
                    None => w.push((id, 1)),
                }
            }
            Ok(true)
        })?,
    )?;
    Ok(())
}
