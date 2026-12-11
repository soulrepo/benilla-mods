//! ClassicAPI's `C_Map` zone reads and `C_MapExplorationInfo` (`map/Area.cpp`, `map/Areas.cpp`,
//! `map/Overlays.cpp`, `map/MapExploration.cpp`, `map/WorldSize.cpp`, `map/Coordinates.cpp`'s
//! `GetMapRectOnMap`), over `WorldMapArea.dbc`, `WorldMapOverlay.dbc` and `AreaTable.dbc` as the
//! app seats them (`set_map_tables`).
//!
//! A zone is named by its `AreaTable` id; a continent or instance map, which has none, by
//! `-(WorldMapArea row)`, ClassicAPI's uiMapID scheme.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Table, Value};

use crate::script::Model;

/// One `WorldMapArea.dbc` row.
#[derive(Clone, Debug)]
pub struct MapRow {
    pub id: u32,
    pub map_id: u32,
    pub area_id: u32,
    /// The art folder ("Elwynn"); empty for the stray world row.
    pub name: String,
    /// `(left, right, top, bottom)`: world Y west and east, world X north and south.
    pub loc: (f32, f32, f32, f32),
}

/// One `WorldMapOverlay.dbc` row.
#[derive(Clone, Debug)]
pub struct OverlayRow {
    pub id: u32,
    pub wma: u32,
    pub area_ids: [u32; 4],
    pub map_point: (u32, u32),
    pub texture: String,
    pub size: (u32, u32),
    pub offset: (u32, u32),
    /// `(top, left, bottom, right)`.
    pub hit: (u32, u32, u32, u32),
}

/// One `AreaTable.dbc` row's parts these reads use.
#[derive(Clone, Debug)]
pub struct AreaRow {
    pub name: String,
    pub explore_bit: u32,
    /// `ExplorationLevel`: below 0, the area needs no exploring.
    pub exploration_level: i32,
}

pub struct MapTables {
    /// In file order.
    pub rows: Vec<MapRow>,
    /// In file order.
    pub overlays: Vec<OverlayRow>,
    pub areas: HashMap<u32, AreaRow>,
    /// `AreaTable` ids in file order.
    pub area_order: Vec<u32>,
    /// A file off the patch chain, for the overlay art's sizes.
    pub read: Box<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>,
}

static TABLES: OnceLock<MapTables> = OnceLock::new();

/// Seat the tables (the mod's `app/mod.rs`); a second call is ignored.
pub fn set_map_tables(t: MapTables) {
    let _ = TABLES.set(t);
}

const MAX_TILES: usize = 64;

fn row(t: &MapTables, id: u32) -> Option<&MapRow> {
    t.rows.iter().find(|r| r.id == id)
}

/// `Map::Area::RowForAreaID`: the first row whose area is `area_id`.
fn row_for_area(t: &MapTables, area_id: u32) -> Option<u32> {
    t.rows.iter().find(|r| r.area_id == area_id).map(|r| r.id)
}

/// `RowForUiMapID`: a zone by its area, a continent or instance map by `-row`.
fn row_for_ui_map(t: &MapTables, ui: i64) -> Option<u32> {
    if ui > 0 {
        return row_for_area(t, ui as u32);
    }
    let id = u32::try_from(-ui).ok().filter(|&r| r > 0)?;
    row(t, id).map(|r| r.id)
}

fn valid(r: &MapRow) -> bool {
    let (l, rt, top, b) = r.loc;
    l - rt > 0.0 && top - b > 0.0
}

/// `ContinentRowForMapID`: the continent-spanning row of a map, past the zero-rect world row.
fn continent_row(t: &MapTables, map_id: u32) -> Option<&MapRow> {
    t.rows.iter().find(|r| r.map_id == map_id && r.area_id == 0 && valid(r))
}

/// `CurrentViewRow`: the row the world map shows.
fn view_row(lua: &Lua, t: &MapTables) -> Option<u32> {
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    let s = &model.worldmap;
    if let Some(id) = s.direct_area {
        return Some(id);
    }
    let (c, z) = s.selection;
    if c == 0 {
        // The world sheet: the continent-spanning row with the "World" folder.
        return t.rows.iter().find(|r| r.area_id == 0 && r.name.eq_ignore_ascii_case("World")).map(|r| r.id);
    }
    let cont = s.continents.get(c as usize - 1)?;
    if z == 0 {
        return t.rows.iter().find(|r| r.area_id == 0 && r.name.eq_ignore_ascii_case(&cont.map_file)).map(|r| r.id);
    }
    row_for_area(t, cont.zones.get(z as usize - 1)?.area_id)
}

/// Lua's `IsNumber`: a number, or a string that reads as one.
fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        Value::String(s) => s.to_str().ok()?.trim().parse().ok(),
        _ => None,
    }
}

/// The row an `[areaID]` argument names: that zone, or the one on screen without one.
fn arg_row(lua: &Lua, t: &MapTables, v: &Value) -> Option<u32> {
    match num(v) {
        Some(n) => row_for_area(t, n as i64 as u32),
        None => view_row(lua, t),
    }
}

/// A tile grid resolved against the art that ships (`ResolveTiles`, its Octo quirks).
#[derive(Clone)]
struct Resolved {
    cols: usize,
    rows: usize,
    count: usize,
    upscaled: bool,
    cell: u32,
    files: Vec<(u32, u32)>,
}

thread_local! {
    static RESOLVED: RefCell<HashMap<u32, Resolved>> = RefCell::new(HashMap::new());
}

/// A BLP's dimensions off its header; `None` for no file or none in bounds.
fn blp_dims(t: &MapTables, path: &str) -> Option<(u32, u32)> {
    let bytes = (t.read)(path)?;
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    // BLP1 and BLP2 alike: the size after the magic and two words (BLP2's type word and four
    // format bytes).
    if !matches!(bytes.get(..4)?, b"BLP1" | b"BLP2") {
        return None;
    }
    let (w, h) = (word(12)?, word(16)?);
    (w > 0 && w <= 4096 && h > 0 && h <= 4096).then_some((w, h))
}

fn resolve(t: &MapTables, base: &str, dbc: (u32, u32)) -> Resolved {
    let mut files = Vec::new();
    while files.len() < MAX_TILES {
        match blp_dims(t, &format!("{base}{}.blp", files.len() + 1)) {
            Some(d) => files.push(d),
            None => break,
        }
    }
    let n = files.len();
    let (dw, dh) = (dbc.0 as usize, dbc.1 as usize);
    let dbc_cols = dw.div_ceil(256).max(1);
    let dbc_rows = dh.div_ceil(256).max(1);
    // The full cell: 256, or 256 times an HD patch's scale.
    let cell = files.iter().map(|&(w, h)| w.max(h)).max().unwrap_or(256).max(256);
    let mut cols = dbc_cols;
    let mut width_edge = false;
    for (i, &(w, _)) in files.iter().enumerate().take(dbc_cols + 1) {
        if w < cell {
            cols = i + 1;
            width_edge = true;
            break;
        }
    }
    let mut rows = dbc_rows;
    let mut height_edge = false;
    if let Some(i) = files.iter().position(|&(_, h)| h < cell) {
        rows = i / cols + 1;
        height_edge = true;
    }
    let mut limit = cols * rows;
    let mut upscaled = false;
    if !width_edge && !height_edge && dw % 256 == 0 && dh % 256 == 0 && n > limit && dh > 0 {
        upscaled = true;
        cols = ((n as f64 * dw as f64 / dh as f64).sqrt() + 0.5).floor() as usize;
        cols = cols.clamp(1, n);
        limit = n;
        rows = n.div_ceil(cols);
    }
    Resolved { cols: cols.max(1), rows: rows.max(1), count: limit.min(n), upscaled, cell, files }
}

fn next_pot(v: u32) -> u32 {
    let mut p = 16;
    while p < v {
        p <<= 1;
    }
    p
}

/// `TileGeometry`: tile `i`'s place and size on the canvas, and how much of its file it shows.
fn tile(r: &Resolved, i: usize, dbc: (u32, u32), off: (u32, u32)) -> [f64; 6] {
    let (col, row) = (i % r.cols, i / r.cols);
    if r.upscaled {
        let w = dbc.0 as f64 / r.cols as f64;
        let h = dbc.1 as f64 / r.rows as f64;
        return [off.0 as f64 + col as f64 * w, off.1 as f64 + row as f64 * h, w, h, 1.0, 1.0];
    }
    let scale = r.cell as f64 / 256.0;
    let (mut w, mut h, mut tx, mut ty) = (256.0, 256.0, 1.0, 1.0);
    if col == r.cols - 1 {
        let rem = dbc.0 as i64 - 256 * (r.cols as i64 - 1);
        if rem <= 0 {
            w = r.files[i].0 as f64 / scale;
        } else {
            w = rem as f64;
            tx = rem as f64 / next_pot(rem as u32) as f64;
        }
    }
    if row == r.rows - 1 {
        let rem = dbc.1 as i64 - 256 * (r.rows as i64 - 1);
        if rem <= 0 {
            h = r.files[i].1 as f64 / scale;
        } else {
            h = rem as f64;
            ty = rem as f64 / next_pot(rem as u32) as f64;
        }
    }
    [off.0 as f64 + col as f64 * 256.0, off.1 as f64 + row as f64 * 256.0, w, h, tx, ty]
}

/// `IsAreaExplored`: an area that needs no exploring, or whose bit the player has.
fn area_explored(t: &MapTables, explored: &[u32], area: u32) -> bool {
    let Some(a) = (area > 0).then(|| t.areas.get(&area)).flatten() else { return false };
    if a.exploration_level < 0 {
        return true;
    }
    explored.get((a.explore_bit / 32) as usize).is_some_and(|w| w & (1 << (a.explore_bit % 32)) != 0)
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Explored,
    Unexplored,
}

/// `PushZoneOverlays`: a zone's overlays, each with its resolved tiles.
fn zone_overlays(lua: &Lua, t: &MapTables, wma: Option<u32>, filter: Filter) -> mlua::Result<Table> {
    let out = lua.create_table()?;
    let Some(wma) = wma else { return Ok(out) };
    // With no player the engine keeps no overlays, so none is explored.
    let explored: Option<Vec<u32>> = (filter != Filter::All).then(|| {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        model.worldmap.explored.clone()
    });
    let dir = row(t, wma).map(|r| r.name.as_str()).filter(|n| !n.is_empty()).unwrap_or("World");
    let mut n = 0;
    for o in t.overlays.iter().filter(|o| o.wma == wma) {
        if let Some(ex) = &explored {
            let is = !ex.is_empty() && o.area_ids.iter().any(|&a| area_explored(t, ex, a));
            if (filter == Filter::Explored) != is {
                continue;
            }
        }
        let has_art = !o.texture.is_empty();
        let base = if has_art { format!("Interface\\WorldMap\\{dir}\\{}", o.texture) } else { String::new() };
        let r = has_art.then(|| {
            RESOLVED.with(|c| {
                c.borrow_mut().entry(o.id).or_insert_with(|| resolve(t, &base, o.size)).clone()
            })
        });
        let e = lua.create_table()?;
        e.set("textureName", o.texture.as_str())?;
        e.set("texturePath", base.as_str())?;
        e.set("textureWidth", if has_art { o.size.0 } else { 0 })?;
        e.set("textureHeight", if has_art { o.size.1 } else { 0 })?;
        e.set("offsetX", o.offset.0)?;
        e.set("offsetY", o.offset.1)?;
        e.set("mapPointX", o.map_point.0)?;
        e.set("mapPointY", o.map_point.1)?;
        e.set("hitRectTop", o.hit.0)?;
        e.set("hitRectLeft", o.hit.1)?;
        e.set("hitRectBottom", o.hit.2)?;
        e.set("hitRectRight", o.hit.3)?;
        let ids = lua.create_table()?;
        let mut k = 0;
        for &a in o.area_ids.iter().filter(|&&a| a != 0) {
            k += 1;
            ids.raw_set(k, a)?;
        }
        e.set("areaIDs", ids)?;
        e.set("areaID", o.area_ids.iter().copied().find(|&a| a != 0).unwrap_or(0))?;
        let tiles = lua.create_table()?;
        let files = lua.create_table()?;
        if let Some(r) = &r {
            e.set("tileCols", r.cols)?;
            e.set("tileRows", r.rows)?;
            e.set("upscaled", r.upscaled)?;
            for i in 0..r.count {
                let [x, y, w, h, tx, ty] = tile(r, i, o.size, o.offset);
                let file = format!("{base}{}", i + 1);
                let tt = lua.create_table()?;
                tt.set("file", file.as_str())?;
                tt.set("width", w)?;
                tt.set("height", h)?;
                tt.set("texCoordX", tx)?;
                tt.set("texCoordY", ty)?;
                tt.set("offsetX", x)?;
                tt.set("offsetY", y)?;
                tiles.raw_set(i + 1, tt)?;
                files.raw_set(i + 1, file)?;
            }
        }
        e.set("tiles", tiles)?;
        e.set("fileDataIDs", files)?;
        n += 1;
        out.raw_set(n, e)?;
    }
    Ok(out)
}

fn ns(lua: &Lua, name: &str) -> mlua::Result<Table> {
    let g = lua.globals();
    match g.get::<Value>(name)? {
        Value::Table(t) => Ok(t),
        _ => {
            let t = lua.create_table()?;
            g.set(name, t.clone())?;
            Ok(t)
        }
    }
}

fn tables() -> Option<&'static MapTables> {
    TABLES.get()
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let c_map = ns(lua, "C_Map")?;
    let explore = ns(lua, "C_MapExplorationInfo")?;

    // C_Map.GetMapOverlays([areaID]): every overlay of the zone, explored or not.
    c_map.set(
        "GetMapOverlays",
        lua.create_function(|lua, a: Value| {
            let Some(t) = tables() else { return lua.create_table() };
            zone_overlays(lua, t, arg_row(lua, t, &a), Filter::All)
        })?,
    )?;
    explore.set(
        "GetExploredMapTextures",
        lua.create_function(|lua, a: Value| {
            let Some(t) = tables() else { return lua.create_table() };
            zone_overlays(lua, t, arg_row(lua, t, &a), Filter::Explored)
        })?,
    )?;
    explore.set(
        "GetUnexploredMapTextures",
        lua.create_function(|lua, a: Value| {
            let Some(t) = tables() else { return lua.create_table() };
            zone_overlays(lua, t, arg_row(lua, t, &a), Filter::Unexplored)
        })?,
    )?;

    // C_Map.GetAreaInfo(areaID) -> name, or nil.
    c_map.set(
        "GetAreaInfo",
        lua.create_function(|_, a: Value| {
            let name = num(&a)
                .map(|n| n as i64)
                .filter(|&n| n > 0)
                .and_then(|n| tables()?.areas.get(&(n as u32)))
                .map(|r| r.name.clone());
            Ok(name)
        })?,
    )?;
    // C_Map.GetAreas() -> { [areaID] = name }.
    c_map.set(
        "GetAreas",
        lua.create_function(|lua, ()| {
            let out = lua.create_table()?;
            if let Some(t) = tables() {
                for id in &t.area_order {
                    if let Some(a) = t.areas.get(id) {
                        out.raw_set(*id, a.name.as_str())?;
                    }
                }
            }
            Ok(out)
        })?,
    )?;
    // C_Map.GetMapAreaIDs() -> { [art folder] = areaID } for every zone row.
    c_map.set(
        "GetMapAreaIDs",
        lua.create_function(|lua, ()| {
            let out = lua.create_table()?;
            if let Some(t) = tables() {
                for r in t.rows.iter().filter(|r| r.area_id != 0 && !r.name.is_empty()) {
                    out.set(r.name.as_str(), r.area_id)?;
                }
            }
            Ok(out)
        })?,
    )?;
    // C_Map.GetMapWorldSize([areaID]) -> width, height in yards; nothing for no map.
    c_map.set(
        "GetMapWorldSize",
        lua.create_function(|lua, a: Value| {
            let Some(t) = tables() else { return Ok(MultiValue::new()) };
            let Some(r) = arg_row(lua, t, &a).and_then(|id| row(t, id)) else {
                return Ok(MultiValue::new());
            };
            let (l, rt, top, b) = r.loc;
            Ok(MultiValue::from_vec(vec![
                Value::Number(f64::from(l) - f64::from(rt)),
                Value::Number(f64::from(top) - f64::from(b)),
            ]))
        })?,
    )?;
    // C_Map.GetMapRectOnMap(uiMapID, topUiMapID) -> minX, maxX, minY, maxY, the zone's rect on
    // the top map (its own continent's when that is no map); nothing for no map.
    c_map.set(
        "GetMapRectOnMap",
        lua.create_function(|_, (a, b): (Value, Value)| {
            let Some(t) = tables() else { return Ok(MultiValue::new()) };
            let area = num(&a).map_or(0, |n| n as i64);
            let top = num(&b).map_or(0, |n| n as i64);
            let Some(r) = row_for_ui_map(t, area).and_then(|id| row(t, id)) else {
                return Ok(MultiValue::new());
            };
            let top_row = (top != 0)
                .then(|| row_for_ui_map(t, top))
                .flatten()
                .and_then(|id| row(t, id))
                .or_else(|| continent_row(t, r.map_id));
            let Some(tr) = top_row.filter(|tr| valid(tr)) else { return Ok(MultiValue::new()) };
            let (tl, trt, tt, tb) = tr.loc;
            let px = |y: f32| (f64::from(tl) - f64::from(y)) / (f64::from(tl) - f64::from(trt));
            let py = |x: f32| (f64::from(tt) - f64::from(x)) / (f64::from(tt) - f64::from(tb));
            let (l, rt, top, bottom) = r.loc;
            let (ax, ay, bx, by) = (px(l), py(top), px(rt), py(bottom));
            Ok(MultiValue::from_vec(vec![
                Value::Number(ax.min(bx)),
                Value::Number(ax.max(bx)),
                Value::Number(ay.min(by)),
                Value::Number(ay.max(by)),
            ]))
        })?,
    )?;
    Ok(())
}
