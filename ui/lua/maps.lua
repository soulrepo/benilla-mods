-- C_Map's position reads (map/Coordinates.cpp) and the user waypoint (map/Waypoint.cpp), over
-- the map rects ui/map.rs reads. A position on a map runs 0 to 1 on each axis, x west to east
-- (world Y) and y north to south (world X).
local C = C_Map

local function rect_of(ui)
    local l, r, t, b, map = __classicapi_map_rect(ui)
    if not l then return nil end
    return { left = l, right = r, top = t, bottom = b, map = map }
end
local function valid(rc) return rc and rc.left - rc.right > 0 and rc.top - rc.bottom > 0 end
-- PercentInRow: a world point as a fraction of a map.
local function percent(rc, x, y)
    if not valid(rc) then return nil end
    return (rc.left - y) / (rc.left - rc.right), (rc.top - x) / (rc.top - rc.bottom)
end
-- WorldFromRow: a fraction of a map as a world point.
local function world(rc, px, py)
    if not valid(rc) then return nil end
    return rc.top - py * (rc.top - rc.bottom), rc.left - px * (rc.left - rc.right)
end
local function on_map(px, py) return px >= 0 and px <= 1 and py >= 0 and py <= 1 end
local function xy(v)
    if type(v) ~= "table" then return nil end
    return tonumber(v.x) or 0, tonumber(v.y) or 0
end

-- C_Map.GetPlayerMapPosition(uiMapID, unit[, vector]) -> the unit's position on the map, written
-- into `vector` when one is given; nil off the map.
function C.GetPlayerMapPosition(ui, unit, out)
    if not tonumber(ui) or type(unit) ~= "string" then return nil end
    local rc = rect_of(tonumber(ui))
    local x, y = __classicapi_unit_world(unit)
    if not rc or not x then return nil end
    local px, py = percent(rc, x, y)
    if not px or not on_map(px, py) then return nil end
    if type(out) == "table" then
        out.x, out.y = px, py
        return out
    end
    return CreateVector2D(px, py)
end

-- C_Map.GetWorldPosFromMapPos(uiMapID, mapPosition) -> continentID, worldPosition (x north,
-- y west); nil for a map with no world coordinates.
function C.GetWorldPosFromMapPos(ui, pos)
    if not tonumber(ui) or type(pos) ~= "table" then return nil end
    local rc = rect_of(tonumber(ui))
    local mx, my = xy(pos)
    local wx, wy = world(rc, mx, my)
    if not wx then return nil end
    return rc.map, CreateVector2D(wx, wy)
end

-- C_Map.GetMapPosFromWorldPos(continentID, worldPosition[, overrideUiMapID]) -> uiMapID,
-- mapPosition: the zone holding the point, or the override map when it holds it.
function C.GetMapPosFromWorldPos(continent, pos, override)
    if not tonumber(continent) or type(pos) ~= "table" then return nil end
    local wx, wy = xy(pos)
    if tonumber(override) then
        local px, py = percent(rect_of(tonumber(override)), wx, wy)
        if not px or not on_map(px, py) then return nil end
        return tonumber(override), CreateVector2D(px, py)
    end
    local area, mx, my = __classicapi_map_zone_at(tonumber(continent), wx, wy)
    if not area then return nil end
    return area, CreateVector2D(mx / 100, my / 100)
end

-- ── The user waypoint ───────────────────────────────────────────────────────────────────────
local wp
local function supports(ui) return valid(rect_of(ui)) end
local function point(ui, x, y, z)
    local p = { uiMapID = ui, position = CreateVector2D(x, y) }
    if z then p.z = z end
    return p
end
function C.CanSetUserWaypointOnMap(ui)
    return tonumber(ui) ~= nil and supports(tonumber(ui))
end
-- SetUserWaypoint(point) -> whether it was set: a UiMapPoint on a map with world coordinates.
function C.SetUserWaypoint(p)
    if type(p) ~= "table" or not tonumber(p.uiMapID) or type(p.position) ~= "table" then return false end
    local ui = tonumber(p.uiMapID)
    if not supports(ui) then return false end
    local x, y = xy(p.position)
    wp = { ui = ui, x = x, y = y, z = tonumber(p.z) }
    __classicapi_fire("USER_WAYPOINT_UPDATED")
    return true
end
function C.GetUserWaypoint()
    if not wp then return nil end
    return point(wp.ui, wp.x, wp.y, wp.z)
end
function C.HasUserWaypoint() return wp ~= nil end
function C.ClearUserWaypoint()
    local had = wp ~= nil
    wp = nil
    if had then __classicapi_fire("USER_WAYPOINT_UPDATED") end
end
-- GetUserWaypointPositionForMap(uiMapID) -> the waypoint's position on another map; nil off it.
function C.GetUserWaypointPositionForMap(ui)
    ui = tonumber(ui)
    if not ui or not wp then return nil end
    if ui == wp.ui then return CreateVector2D(wp.x, wp.y) end
    local wx, wy = world(rect_of(wp.ui), wp.x, wp.y)
    if not wx then return nil end
    local px, py = percent(rect_of(ui), wx, wy)
    if not px or not on_map(px, py) then return nil end
    return CreateVector2D(px, py)
end
function C.GetUserWaypointHyperlink()
    if not wp then return nil end
    return string.format("|cffffff00|Hworldmap:%d:%d:%d|h[Map Pin Location]|h|r", wp.ui,
        math.floor(wp.x * 10000 + 0.5), math.floor(wp.y * 10000 + 0.5))
end
-- GetUserWaypointFromHyperlink(text) -> the map point of the first map pin link in it.
function C.GetUserWaypointFromHyperlink(text)
    if type(text) ~= "string" and type(text) ~= "number" then return nil end
    local _, _, id, x, y = string.find(tostring(text), "worldmap:(%-?%d+):(%-?%d+):(%-?%d+)")
    if not id then return nil end
    return point(tonumber(id), tonumber(x) / 10000, tonumber(y) / 10000)
end
