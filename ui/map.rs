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
    /// A BLP's size and alpha bytes, for the overlay art's coverage.
    #[allow(clippy::type_complexity)]
    pub decode: Box<dyn Fn(&[u8]) -> Option<(u32, u32, Vec<u8>)> + Send + Sync>,
    /// Whether the patch chain holds a file, for the map art.
    pub exists: Box<dyn Fn(&str) -> bool + Send + Sync>,
    /// `Map.dbc`: id to (name, instance type).
    pub maps: HashMap<u32, (String, i32)>,
    /// `AreaTrigger.dbc`, by id.
    pub triggers: Vec<TriggerRow>,
}

/// One `AreaTrigger.dbc` row.
#[derive(Clone, Debug)]
pub struct TriggerRow {
    pub id: u32,
    pub map_id: u32,
    pub pos: [f32; 3],
    pub radius: f32,
    /// Length, width, height.
    pub size: [f32; 3],
    pub yaw: f32,
}

/// The query `C_Map.GetBestMapForUnit` asks: the zone of the player (`None`) or of a group member.
pub struct UnitZone(pub Option<u64>);

impl crate::script::live::LiveQuery for UnitZone {
    type Answer = Option<u32>;
}

/// A held unit's world x, y, z.
pub struct UnitWorld(pub u64);

impl crate::script::live::LiveQuery for UnitWorld {
    type Answer = Option<[f32; 3]>;
}

/// The whole-world map's uiMapID.
const WORLD_UI_MAP: i64 = 947;
/// The world map canvas.
const CANVAS: (f64, f64) = (1002.0, 668.0);
const TILE: u32 = 256;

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

thread_local! {
    /// The alpha of each overlay art file looked at, by its path.
    #[allow(clippy::type_complexity)]
    static ALPHAS: RefCell<HashMap<String, Option<(u32, u32, Vec<u8>)>>> = RefCell::new(HashMap::new());
}

/// `Overlays::ArtAlphaAt`: the alpha an overlay's art draws on the canvas pixel under a point; a
/// later tile lies over an earlier one.
fn art_alpha(t: &MapTables, dir: &str, o: &OverlayRow, x: f64, y: f64) -> u8 {
    if o.texture.is_empty() {
        return 0;
    }
    let base = format!("Interface\\WorldMap\\{dir}\\{}", o.texture);
    let r = RESOLVED.with(|c| c.borrow_mut().entry(o.id).or_insert_with(|| resolve(t, &base, o.size)).clone());
    let (px, py) = (x.floor() + 0.5, y.floor() + 0.5);
    let mut alpha = 0;
    for i in 0..r.files.len() {
        let [tx, ty, w, h, cx, cy] = tile(&r, i, o.size, o.offset);
        let (u, v) = ((px - tx) / w, (py - ty) / h);
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            continue;
        }
        let path = format!("{base}{}.blp", i + 1);
        ALPHAS.with(|c| {
            let mut c = c.borrow_mut();
            let art = c.entry(path.clone()).or_insert_with(|| (t.decode)(&(t.read)(&path)?));
            if let Some((fw, fh, a)) = art {
                let fx = ((u * cx * f64::from(*fw)) as u32).min(*fw - 1);
                let fy = ((v * cy * f64::from(*fh)) as u32).min(*fh - 1);
                alpha = a.get((fy * *fw + fx) as usize).copied().unwrap_or(0);
            }
        });
    }
    alpha
}

/// `C_MapExplorationInfo.GetExploredAreaIDsAtPosition`: the explored areas whose art covers a
/// point of a map, the most opaque art's first.
fn explored_at(lua: &Lua, t: &MapTables, ui: i64, nx: f64, ny: f64) -> Vec<u32> {
    const COVERS: u8 = 128;
    let Some(wma) = row_for_ui_map(t, ui) else { return Vec::new() };
    let explored = lua.app_data_ref::<Model>().expect("model app_data").worldmap.explored.clone();
    if explored.is_empty() {
        return Vec::new();
    }
    let dir = row(t, wma).map(|r| r.name.as_str()).filter(|n| !n.is_empty()).unwrap_or("World");
    let mut hits: Vec<(u8, &OverlayRow)> = t
        .overlays
        .iter()
        .filter(|o| o.wma == wma && o.area_ids.iter().any(|&a| area_explored(t, &explored, a)))
        .map(|o| (art_alpha(t, dir, o, nx * 1002.0, ny * 668.0), o))
        .filter(|h| h.0 >= COVERS)
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    let mut out = Vec::new();
    for a in hits.iter().flat_map(|h| h.1.area_ids.iter().copied()) {
        if area_explored(t, &explored, a) && !out.contains(&a) {
            out.push(a);
        }
    }
    out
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

    lua.globals().set(
        "__classicapi_explored_at",
        lua.create_function(|lua, (ui, x, y): (i64, f64, f64)| {
            Ok(tables().map(|t| explored_at(lua, t, ui, x, y)).unwrap_or_default())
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
    install_info(lua, &c_map)?;
    Ok(())
}

/// A row's rect as `Map::Area::Rect`: (left, right, top, bottom).
fn rect(r: &MapRow) -> (f64, f64, f64, f64) {
    let (l, rt, t, b) = r.loc;
    (f64::from(l), f64::from(rt), f64::from(t), f64::from(b))
}

/// `Map::Instance::Type`: -1 for a map with no `Map.dbc` row.
fn instance_type(t: &MapTables, map_id: u32) -> i32 {
    t.maps.get(&map_id).map_or(-1, |m| m.1)
}

/// `IsStrayRow`: a continent's row that is not its continent-spanning one.
fn stray(t: &MapTables, r: &MapRow) -> bool {
    instance_type(t, r.map_id) == 0 && continent_row(t, r.map_id).map(|c| c.id) != Some(r.id)
}

/// `OverlayMargin`: how deep a point (percent of the zone canvas) sits in the row's deepest
/// overlay hit rect, -1 for none.
fn overlay_margin(t: &MapTables, wma: u32, x: f64, y: f64) -> f64 {
    let (cx, cy) = (x / 100.0 * CANVAS.0, y / 100.0 * CANVAS.1);
    let mut best = -1.0f64;
    for o in t.overlays.iter().filter(|o| o.wma == wma) {
        let (ht, hl, hb, hr) = (f64::from(o.hit.0), f64::from(o.hit.1), f64::from(o.hit.2), f64::from(o.hit.3));
        let (sw, sh) = (hr - hl, hb - ht);
        if sw <= 0.0 || sh <= 0.0 || cx < hl || cx > hr || cy < ht || cy > hb {
            continue;
        }
        let m = ((cx - hl).min(hr - cx) / sw).min((cy - ht).min(hb - cy) / sh);
        best = best.max(m);
    }
    best
}

/// `ZonePercent`: the zone of a continent holding a world point, the one whose overlays hold it
/// deepest, else the one whose rect holds it deepest; with the point in percent of that zone.
fn zone_at(t: &MapTables, map_id: u32, x: f64, y: f64) -> Option<(u32, f64, f64)> {
    let mut land: Option<(f64, u32, f64, f64)> = None;
    let mut boxed: Option<(f64, u32, f64, f64)> = None;
    for r in t.rows.iter().filter(|r| r.map_id == map_id && r.area_id != 0 && valid(r)) {
        let (l, rt, top, b) = rect(r);
        if !(x >= b && x <= top && y >= rt && y <= l) {
            continue;
        }
        let mx = (l - y) / (l - rt) * 100.0;
        let my = (top - x) / (top - b) * 100.0;
        let margin = ((x - b).min(top - x) / (top - b)).min((y - rt).min(l - y) / (l - rt));
        if boxed.is_none_or(|bx| margin > bx.0) {
            boxed = Some((margin, r.area_id, mx, my));
        }
        let o = overlay_margin(t, r.id, mx, my);
        if o >= 0.0 && land.is_none_or(|ld| o > ld.0) {
            land = Some((o, r.area_id, mx, my));
        }
    }
    land.or(boxed).map(|(_, a, mx, my)| (a, mx, my))
}

/// `ContinentPercent`: a world point as a 0..1 position on its continent's map.
pub(super) fn continent_point(map_id: u32, x: f64, y: f64) -> Option<(f64, f64)> {
    let t = tables()?;
    let (l, rt, top, b) = rect(continent_row(t, map_id)?);
    let inside = x >= b && x <= top && y >= rt && y <= l;
    inside.then(|| ((l - y) / (l - rt), (top - x) / (top - b)))
}

/// `ZonePercent`: the zone a world point lies in, with its place there in percent.
pub(super) fn zone_point(map_id: u32, x: f64, y: f64) -> Option<(u32, f64, f64)> {
    zone_at(tables()?, map_id, x, y)
}

/// `ResolveZoneByName` and `PercentInZone`: the area of that name (else the first whose name begins
/// with it as a word), when its own map holds the point, with the place in percent.
pub(super) fn point_in_named_area(name: &str, x: f64, y: f64) -> Option<(u32, f64, f64)> {
    let t = tables()?;
    if name.is_empty() {
        return None;
    }
    let find = |f: &dyn Fn(&str) -> bool| t.areas.iter().filter(|(_, a)| f(&a.name)).map(|(id, _)| *id).min();
    let starts = |n: &str| {
        n.as_bytes().get(name.len()) == Some(&b' ') && n.as_bytes()[..name.len()].eq_ignore_ascii_case(name.as_bytes())
    };
    let area = find(&|n| n.eq_ignore_ascii_case(name)).or_else(|| find(&starts))?;
    let r = t.rows.iter().find(|r| r.area_id == area && valid(r))?;
    let (l, rt, top, b) = rect(r);
    let inside = x >= b && x <= top && y >= rt && y <= l;
    inside.then(|| (area, (l - y) / (l - rt) * 100.0, (top - x) / (top - b) * 100.0))
}

/// `PushMapInfo`: `None` for an ID that names no map, or a stray continent row.
fn map_info(lua: &Lua, t: &MapTables, ui: i64) -> mlua::Result<Option<Table>> {
    let (name, kind, parent) = if ui == WORLD_UI_MAP {
        ("World".to_string(), 1, 0)
    } else {
        let Some(r) = row_for_ui_map(t, ui).and_then(|id| row(t, id)) else { return Ok(None) };
        if ui > 0 {
            let name = t.areas.get(&(ui as u32)).map(|a| a.name.clone()).unwrap_or_default();
            (name, 3, continent_row(t, r.map_id).map_or(0, |c| -i64::from(c.id)))
        } else {
            if stray(t, r) {
                return Ok(None);
            }
            let name = t.maps.get(&r.map_id).map_or_else(|| r.name.clone(), |m| m.0.clone());
            if instance_type(t, r.map_id) == 0 {
                (name, 2, WORLD_UI_MAP)
            } else {
                (name, 4, 0)
            }
        }
    };
    let out = lua.create_table()?;
    out.set("mapID", ui)?;
    out.set("name", name)?;
    out.set("mapType", kind)?;
    out.set("parentMapID", parent)?;
    out.set("flags", 0)?;
    Ok(Some(out))
}

/// `MapDir`: the art folder of a map, "World" for the world map.
fn map_dir(t: &MapTables, ui: i64) -> Option<String> {
    if ui == WORLD_UI_MAP {
        return Some("World".into());
    }
    row_for_ui_map(t, ui).and_then(|id| row(t, id)).map(|r| r.name.clone()).filter(|n| !n.is_empty())
}

fn tile_path(dir: &str, n: u32) -> String {
    format!("Interface\\WorldMap\\{dir}\\{dir}{n}")
}

fn has_art(t: &MapTables, ui: i64) -> bool {
    map_dir(t, ui).is_some_and(|d| (t.exists)(&format!("{}.blp", tile_path(&d, 1))))
}

fn trigger_info(lua: &Lua, t: &MapTables, tr: &TriggerRow) -> mlua::Result<Table> {
    let out = lua.create_table()?;
    out.set("id", tr.id)?;
    out.set("mapID", tr.map_id)?;
    out.set("x", tr.pos[0])?;
    out.set("y", tr.pos[1])?;
    out.set("z", tr.pos[2])?;
    out.set("radius", tr.radius)?;
    out.set("isBox", tr.size.iter().any(|&v| v != 0.0))?;
    out.set("boxLength", tr.size[0])?;
    out.set("boxWidth", tr.size[1])?;
    out.set("boxHeight", tr.size[2])?;
    out.set("boxYaw", tr.yaw)?;
    if let Some((area, mx, my)) = zone_at(t, tr.map_id, f64::from(tr.pos[0]), f64::from(tr.pos[1])) {
        out.set("areaID", area)?;
        out.set("mapX", mx)?;
        out.set("mapY", my)?;
    }
    Ok(out)
}

/// `map/MapInfo.cpp`, `map/Info.cpp`, `map/AreaTriggers.cpp`, and the reads the Lua half of
/// `map/Coordinates.cpp` and `map/Waypoint.cpp` (lua/maps.lua) builds on.
fn install_info(lua: &Lua, c_map: &Table) -> mlua::Result<()> {
    let id_of = |v: &Value| num(v).map(|n| n as i64);
    c_map.set(
        "GetMapInfo",
        lua.create_function(move |lua, v: Value| {
            let (Some(t), Some(ui)) = (tables(), id_of(&v)) else { return Ok(None) };
            map_info(lua, t, ui)
        })?,
    )?;
    // GetMapChildrenInfo(uiMapID): the continents under the world map, the zones under a continent.
    c_map.set(
        "GetMapChildrenInfo",
        lua.create_function(move |lua, v: Value| {
            let out = lua.create_table()?;
            let (Some(t), Some(ui)) = (tables(), id_of(&v)) else { return Ok(out) };
            let parent = (ui < 0)
                .then(|| row_for_ui_map(t, ui).and_then(|id| row(t, id)))
                .flatten()
                .filter(|r| !stray(t, r))
                .map(|r| r.map_id);
            if ui != WORLD_UI_MAP && parent.is_none() {
                return Ok(out);
            }
            let mut n = 0;
            for r in &t.rows {
                let child = if ui == WORLD_UI_MAP {
                    if r.area_id != 0 || instance_type(t, r.map_id) != 0 || continent_row(t, r.map_id).map(|c| c.id) != Some(r.id) {
                        continue;
                    }
                    -i64::from(r.id)
                } else {
                    if r.area_id == 0 || Some(r.map_id) != parent {
                        continue;
                    }
                    i64::from(r.area_id)
                };
                if let Some(info) = map_info(lua, t, child)? {
                    n += 1;
                    out.raw_set(n, info)?;
                }
            }
            Ok(out)
        })?,
    )?;
    // GetMapInfoAtPosition(uiMapID, x, y): the zone at a point of a map.
    c_map.set(
        "GetMapInfoAtPosition",
        lua.create_function(move |lua, (a, b, c): (Value, Value, Value)| {
            let (Some(t), Some(ui), Some(px), Some(py)) = (tables(), id_of(&a), num(&b), num(&c)) else { return Ok(None) };
            let Some(r) = row_for_ui_map(t, ui).and_then(|id| row(t, id)).filter(|r| valid(r)) else { return Ok(None) };
            let (l, rt, top, bt) = rect(r);
            let (wy, wx) = (l - px * (l - rt), top - py * (top - bt));
            match zone_at(t, r.map_id, f64::from(wx as f32), f64::from(wy as f32)) {
                Some((area, _, _)) => map_info(lua, t, i64::from(area)),
                None => Ok(None),
            }
        })?,
    )?;
    c_map.set("GetFallbackWorldMapID", lua.create_function(|_, ()| Ok(WORLD_UI_MAP))?)?;
    c_map.set(
        "MapHasArt",
        lua.create_function(move |_, v: Value| Ok(tables().zip(id_of(&v)).is_some_and(|(t, ui)| has_art(t, ui))))?,
    )?;
    c_map.set(
        "GetMapArtLayers",
        lua.create_function(move |lua, v: Value| {
            let out = lua.create_table()?;
            if tables().zip(id_of(&v)).is_some_and(|(t, ui)| has_art(t, ui)) {
                let layer = lua.create_table()?;
                layer.set("layerWidth", CANVAS.0)?;
                layer.set("layerHeight", CANVAS.1)?;
                layer.set("tileWidth", TILE)?;
                layer.set("tileHeight", TILE)?;
                layer.set("minScale", 1)?;
                layer.set("maxScale", 1)?;
                layer.set("additionalZoomSteps", 0)?;
                out.raw_set(1, layer)?;
            }
            Ok(out)
        })?,
    )?;
    c_map.set(
        "GetMapArtLayerTextures",
        lua.create_function(move |lua, (a, b): (Value, Value)| {
            let out = lua.create_table()?;
            let (Some(t), Some(ui), Some(layer)) = (tables(), id_of(&a), id_of(&b)) else { return Ok(out) };
            let Some(dir) = (layer == 1).then(|| map_dir(t, ui)).flatten() else { return Ok(out) };
            let mut n = 0;
            for i in 1..=12 {
                let path = tile_path(&dir, i);
                if (t.exists)(&format!("{path}.blp")) {
                    n += 1;
                    out.raw_set(n, path)?;
                }
            }
            Ok(out)
        })?,
    )?;
    c_map.set(
        "GetAreaTriggerInfo",
        lua.create_function(move |lua, v: Value| {
            let (Some(t), Some(id)) = (tables(), id_of(&v)) else { return Ok(None) };
            match t.triggers.iter().find(|tr| i64::from(tr.id) == id) {
                Some(tr) => trigger_info(lua, t, tr).map(Some),
                None => Ok(None),
            }
        })?,
    )?;
    c_map.set(
        "GetAreaTriggers",
        lua.create_function(move |lua, v: Value| {
            let out = lua.create_table()?;
            let Some(t) = tables() else { return Ok(out) };
            let want = id_of(&v);
            let mut n = 0;
            for tr in t.triggers.iter().filter(|tr| want.is_none_or(|m| i64::from(tr.map_id) == m)) {
                n += 1;
                out.raw_set(n, trigger_info(lua, t, tr)?)?;
            }
            Ok(out)
        })?,
    )?;
    // GetBestMapForUnit(unit): the zone of the player or a member of the player's group.
    c_map.set(
        "GetBestMapForUnit",
        lua.create_function(|lua, v: Value| {
            let Value::String(s) = v else { return Ok(None) };
            let token = s.to_string_lossy();
            let (me, guid) = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                (
                    crate::script::unit::guid_of(lua, &model, "player").ok().flatten(),
                    crate::script::unit::guid_of(lua, &model, &token).ok().flatten(),
                )
            };
            let who = match guid.filter(|&g| g != 0) {
                _ if token == "player" => None,
                Some(g) if Some(g) == me => None,
                Some(g) => Some(g),
                None => return Ok(None),
            };
            Ok(crate::script::live::ask(lua, &UnitZone(who)).flatten().filter(|&a| a != 0))
        })?,
    )?;

    let g = lua.globals();
    // __classicapi_map_rect(uiMapID) -> left, right, top, bottom, mapID; nothing for no map.
    g.set(
        "__classicapi_map_rect",
        lua.create_function(move |_, v: Value| {
            let Some(r) = tables().zip(id_of(&v)).and_then(|(t, ui)| row(t, row_for_ui_map(t, ui)?)) else {
                return Ok(MultiValue::new());
            };
            let (l, rt, top, b) = rect(r);
            Ok(MultiValue::from_vec(vec![
                Value::Number(l),
                Value::Number(rt),
                Value::Number(top),
                Value::Number(b),
                Value::Integer(i64::from(r.map_id)),
            ]))
        })?,
    )?;
    // __classicapi_map_zone_at(mapID, x, y) -> areaID, mapX, mapY (percent); nothing off every zone.
    g.set(
        "__classicapi_map_zone_at",
        lua.create_function(|_, (m, x, y): (f64, f64, f64)| {
            let Some(t) = tables() else { return Ok(MultiValue::new()) };
            Ok(match zone_at(t, m as u32, f64::from(x as f32), f64::from(y as f32)) {
                Some((a, mx, my)) => MultiValue::from_vec(vec![Value::Integer(i64::from(a)), Value::Number(mx), Value::Number(my)]),
                None => MultiValue::new(),
            })
        })?,
    )?;
    // __classicapi_unit_world(unit) -> x, y, z of a held unit; nothing otherwise.
    g.set(
        "__classicapi_unit_world",
        lua.create_function(|lua, v: Value| {
            let Value::String(s) = v else { return Ok(MultiValue::new()) };
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &s.to_string_lossy()).ok().flatten()
            };
            Ok(match guid.filter(|&g| g != 0).and_then(|g| crate::script::live::ask(lua, &UnitWorld(g)).flatten()) {
                Some(p) => MultiValue::from_vec(p.iter().map(|v| Value::Number(f64::from(*v))).collect()),
                None => MultiValue::new(),
            })
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kalimdor's continent row, Durotar under it with one overlay, an instance map and the stray
    /// zero-rect world row.
    fn seat() {
        let rows = vec![
            MapRow { id: 1, map_id: 0, area_id: 0, name: "World".into(), loc: (0.0, 0.0, 0.0, 0.0) },
            MapRow { id: 13, map_id: 1, area_id: 0, name: "Kalimdor".into(), loc: (17066.6, -19733.21, 12799.9, -11733.3) },
            MapRow { id: 4, map_id: 1, area_id: 14, name: "Durotar".into(), loc: (-1962.5, -7249.9, 1808.3, -1716.6) },
            MapRow { id: 40, map_id: 33, area_id: 0, name: "ShadowfangKeep".into(), loc: (100.0, 0.0, 100.0, 0.0) },
        ];
        let overlays = vec![OverlayRow {
            id: 1,
            wma: 4,
            area_ids: [367, 0, 0, 0],
            map_point: (0, 0),
            texture: "RazorHill".into(),
            size: (256, 256),
            offset: (0, 0),
            hit: (0, 0, 668, 1002),
        }];
        let mut areas = HashMap::new();
        areas.insert(14, AreaRow { name: "Durotar".into(), explore_bit: 0, exploration_level: 0 });
        let mut maps = HashMap::new();
        maps.insert(0, ("Eastern Kingdoms".to_string(), 0));
        maps.insert(1, ("Kalimdor".to_string(), 0));
        maps.insert(33, ("Shadowfang Keep".to_string(), 1));
        set_map_tables(MapTables {
            rows,
            overlays,
            areas,
            area_order: vec![14],
            read: Box::new(|_| None),
            decode: Box::new(|_| None),
            exists: Box::new(|p| p.eq_ignore_ascii_case("Interface\\WorldMap\\Durotar\\Durotar1.blp")),
            maps,
            triggers: vec![TriggerRow { id: 2, map_id: 1, pos: [300.0, -4500.0, 10.0], radius: 5.0, size: [0.0; 3], yaw: 0.0 }],
        });
    }

    #[test]
    fn maps_read_their_tree_art_positions_and_the_user_waypoint() {
        seat();
        let s = crate::script::UiScript::new().unwrap();
        s.run(
            "local w = C_Map.GetMapInfo(947) assert(w.mapType == 1 and w.name == 'World') \n\
             local k = C_Map.GetMapInfo(-13) assert(k.mapType == 2 and k.parentMapID == 947 and k.name == 'Kalimdor') \n\
             local d = C_Map.GetMapInfo(14) assert(d.mapType == 3 and d.parentMapID == -13 and d.name == 'Durotar') \n\
             assert(C_Map.GetMapInfo(-40).mapType == 4 and C_Map.GetMapInfo(-1) == nil and C_Map.GetMapInfo(99) == nil) \n\
             local c = C_Map.GetMapChildrenInfo(947) assert(table.getn(c) == 1 and c[1].mapID == -13) \n\
             c = C_Map.GetMapChildrenInfo(-13) assert(table.getn(c) == 1 and c[1].mapID == 14) \n\
             assert(table.getn(C_Map.GetMapChildrenInfo(14)) == 0) \n\
             assert(C_Map.MapHasArt(14) and not C_Map.MapHasArt(-13)) \n\
             local t = C_Map.GetMapArtLayerTextures(14, 1) assert(table.getn(t) == 1 and t[1] == 'Interface\\\\WorldMap\\\\Durotar\\\\Durotar1') \n\
             assert(C_Map.GetMapArtLayers(14)[1].layerWidth == 1002) \n\
             assert(C_Map.GetFallbackWorldMapID() == 947) \n\
             local tr = C_Map.GetAreaTriggerInfo(2) assert(tr.areaID == 14 and not tr.isBox and tr.radius == 5) \n\
             assert(table.getn(C_Map.GetAreaTriggers(1)) == 1 and table.getn(C_Map.GetAreaTriggers(0)) == 0) \n\
             local cont, wpos = C_Map.GetWorldPosFromMapPos(14, CreateVector2D(0.5, 0.5)) \n\
             assert(cont == 1 and math.abs(wpos.x - 45.85) < 0.01 and math.abs(wpos.y - (-4606.2)) < 0.01, wpos.x) \n\
             local area, mpos = C_Map.GetMapPosFromWorldPos(1, wpos) \n\
             assert(area == 14 and math.abs(mpos.x - 0.5) < 1e-3 and math.abs(mpos.y - 0.5) < 1e-3) \n\
             assert(C_Map.GetMapInfoAtPosition(-13, 0.5, 0.5) == nil) \n\
             local fired = 0 \n\
             local f = CreateFrame('Frame') f:RegisterEvent('USER_WAYPOINT_UPDATED') f:SetScript('OnEvent', function() fired = fired + 1 end) \n\
             assert(not C_Map.SetUserWaypoint(UiMapPoint.CreateFromCoordinates(-1, 0.1, 0.1))) \n\
             assert(C_Map.SetUserWaypoint(UiMapPoint.CreateFromCoordinates(14, 0.25, 0.75)) and C_Map.HasUserWaypoint()) \n\
             local link = C_Map.GetUserWaypointHyperlink() assert(link == '|cffffff00|Hworldmap:14:2500:7500|h[Map Pin Location]|h|r', link) \n\
             local p = C_Map.GetUserWaypointFromHyperlink(link) assert(p.uiMapID == 14 and p.position.x == 0.25) \n\
             assert(C_Map.GetUserWaypointPositionForMap(14).y == 0.75) \n\
             local onk = C_Map.GetUserWaypointPositionForMap(-13) assert(onk and onk.x > 0 and onk.x < 1) \n\
             C_Map.ClearUserWaypoint() assert(not C_Map.HasUserWaypoint() and C_Map.GetUserWaypoint() == nil) \n\
             assert(fired == 2, fired)",
        )
        .unwrap();
    }
}
