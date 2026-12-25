//! ClassicAPI's flight map reads (`taxi/Map.cpp`, `taxi/Paths.cpp`): the client's flight tables,
//! and the open map's nodes and routes.

use std::sync::OnceLock;

use mlua::{Lua, Table, Value};

use super::map;
use crate::script::live::{ask, LiveQuery};

/// One `TaxiNodes.dbc` row.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: u32,
    pub map: u32,
    pub pos: [f32; 3],
    pub name: String,
    pub horde: bool,
    pub alliance: bool,
}

/// One `TaxiPath.dbc` row.
#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub id: u32,
    pub from: u32,
    pub to: u32,
    pub cost: u32,
}

/// The flight tables, nodes and paths by ID.
pub struct Tables {
    pub nodes: Vec<Node>,
    pub paths: Vec<Path>,
    /// A path's points in order, each its map and place.
    pub points: std::collections::HashMap<u32, Vec<(u32, [f32; 3])>>,
}

static TABLES: OnceLock<Tables> = OnceLock::new();

/// Seat the tables; a second call is ignored.
pub fn set_tables(t: Tables) {
    let _ = TABLES.set(t);
}

/// One slot of the open flight map.
#[derive(Clone, Debug)]
pub struct Slot {
    pub node: u32,
    pub name: String,
    /// 0 current, 1 reachable, 2 not.
    pub state: u32,
    pub pos: (f32, f32),
    /// The nodes from the current one to this one, empty with no route.
    pub route: Vec<u32>,
}

/// The open map's current node and slots.
pub struct SlotsNow;
impl LiveQuery for SlotsNow {
    type Answer = (u32, Vec<Slot>);
}

/// Nodes past this are never on the flight graph.
const MAX_NODE: u32 = 2048;

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => Some(*n),
        Value::Integer(i) => Some(*i as f64),
        Value::String(s) => s.to_string_lossy().trim().parse().ok(),
        _ => None,
    }
}

/// `CreateVector2D(x, y)`.
fn vector(lua: &Lua, x: f64, y: f64) -> mlua::Result<Value> {
    lua.globals().get::<mlua::Function>("CreateVector2D")?.call((x, y))
}

/// The part of a node's name before its first ", ".
fn location(name: &str) -> Option<&str> {
    name.split_once(", ").map(|p| p.0)
}

/// The part after its last ", ".
fn zone(name: &str) -> Option<&str> {
    name.rsplit_once(", ").map(|p| p.1)
}

fn nodes_for_map(lua: &Lua, t: &Tables, want: Option<i64>) -> mlua::Result<Table> {
    let out = lua.create_table()?;
    let mut n = 0;
    for node in &t.nodes {
        if want.is_some_and(|m| m != i64::from(node.map)) || !(node.horde || node.alliance) || node.id >= MAX_NODE {
            continue;
        }
        let endpoint = t.paths.iter().any(|p| p.from == node.id || p.to == node.id);
        if !endpoint || node.name.starts_with("Generic") {
            continue;
        }
        let e = lua.create_table()?;
        let [x, y, z] = node.pos.map(f64::from);
        e.set("nodeID", node.id)?;
        e.set("name", node.name.as_str())?;
        e.set("faction", match (node.horde, node.alliance) {
            (true, true) => 0,
            (false, true) => 2,
            _ => 1,
        })?;
        e.set("reachable", t.paths.iter().any(|p| p.to == node.id))?;
        e.set("mapID", node.map)?;
        e.set("x", x)?;
        e.set("y", y)?;
        e.set("z", z)?;
        let (px, py) = map::continent_point(node.map, x, y).unwrap_or((0.0, 0.0));
        e.set("position", vector(lua, px, py)?)?;
        // The town's or city's own map, then the zone the name ends with, then wherever it lies.
        let named = |part: Option<&str>| part.and_then(|p| map::point_in_named_area(p, x, y));
        let place = named(location(&node.name)).or_else(|| named(zone(&node.name)));
        if let Some((area, mx, my)) = place.or_else(|| map::zone_point(node.map, x, y)) {
            e.set("areaID", area)?;
            e.set("mapX", mx)?;
            e.set("mapY", my)?;
        }
        n += 1;
        out.set(n, e)?;
    }
    Ok(out)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let c: Table = match g.get::<Value>("C_TaxiMap")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    c.set(
        "GetTaxiNodesForMap",
        lua.create_function(|lua, id: Value| match TABLES.get() {
            Some(t) => nodes_for_map(lua, t, number(&id).map(|n| n as i64)),
            None => lua.create_table(),
        })?,
    )?;
    c.set(
        "GetTaxiPaths",
        lua.create_function(|lua, ()| {
            let out = lua.create_table()?;
            for (i, p) in TABLES.get().map_or(&[][..], |t| &t.paths).iter().enumerate() {
                let e = lua.create_table()?;
                e.set("pathID", p.id)?;
                e.set("fromNodeID", p.from)?;
                e.set("toNodeID", p.to)?;
                e.set("cost", p.cost)?;
                out.set(i + 1, e)?;
            }
            Ok(out)
        })?,
    )?;
    c.set(
        "GetTaxiPathWaypoints",
        lua.create_function(|lua, id: Value| {
            let id = number(&id).and_then(|n| u32::try_from(n as i64).ok());
            let Some(points) = id.zip(TABLES.get()).and_then(|(id, t)| t.points.get(&id)) else { return Ok(None) };
            let out = lua.create_table()?;
            for (i, (map, [x, y, z])) in points.iter().enumerate() {
                let e = lua.create_table()?;
                e.set("x", f64::from(*x))?;
                e.set("y", f64::from(*y))?;
                e.set("z", f64::from(*z))?;
                e.set("mapID", *map)?;
                out.set(i + 1, e)?;
            }
            Ok(Some(out))
        })?,
    )?;
    c.set(
        "GetAllTaxiNodes",
        lua.create_function(|lua, ()| {
            let out = lua.create_table()?;
            for (i, s) in ask(lua, &SlotsNow).map(|a| a.1).unwrap_or_default().into_iter().enumerate() {
                let e = lua.create_table()?;
                e.set("slotIndex", i + 1)?;
                e.set("name", s.name)?;
                e.set("nodeID", s.node)?;
                e.set("state", s.state)?;
                e.set("position", vector(lua, s.pos.0.into(), s.pos.1.into())?)?;
                out.set(i + 1, e)?;
            }
            Ok(out)
        })?,
    )?;
    c.set(
        "GetTaxiRoute",
        lua.create_function(|lua, slot: Value| {
            let Some(at) = number(&slot).and_then(|n| usize::try_from(n as i64 - 1).ok()) else { return Ok(None) };
            let Some((current, slots)) = ask(lua, &SlotsNow) else { return Ok(None) };
            let Some(s) = slots.get(at).filter(|s| s.node != current && current != 0) else { return Ok(None) };
            let direct = TABLES.get().is_some_and(|t| t.paths.iter().any(|p| p.from == current && p.to == s.node));
            if direct {
                return lua.create_sequence_from([current, s.node]).map(Some);
            }
            if s.route.len() < 2 {
                return Ok(None);
            }
            lua.create_sequence_from(s.route.iter().copied().take(64)).map(Some)
        })?,
    )?;
    g.set("C_TaxiMap", c)?;
    Ok(())
}
