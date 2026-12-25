-- C_CurveUtil and its two curve objects (curve/Curve.cpp): a list of points in the order of their
-- x, a number or a colour at each, read between them by the curve's type. A colour is kept in
-- bytes, as the client keeps it.

Enum = Enum or {}
Enum.LuaCurveType = { Linear = 0, Step = 1, Cosine = 2, Cubic = 3 }
C_CurveUtil = C_CurveUtil or {}

local getn, floor, huge = table.getn, math.floor, math.huge
local CHANNELS = { "r", "g", "b", "a" }
local MAX_POINTS = 256

local function finite(v, usage, level)
    if type(v) == "string" then v = tonumber(v) end
    if type(v) ~= "number" or v ~= v or v == huge or v == -huge then error(usage, (level or 2) + 1) end
    return v
end
local function field(t, key)
    local v = t[key]
    if type(v) == "string" then v = tonumber(v) end
    if type(v) ~= "number" or v ~= v or v == huge or v == -huge then return nil end
    return v
end
local function byte(v)
    return floor((v < 0 and 0 or (v > 1 and 1 or v)) * 255 + 0.5)
end
local function read_color(c, usage, level)
    if type(c) ~= "table" then error(usage, level + 1) end
    local out = {}
    for i = 1, 4 do
        local v = field(c, CHANNELS[i])
        if not v then error(usage, level + 1) end
        out[i] = byte(v)
    end
    return out
end
local function push_color(c)
    return CreateColor(c[1] / 255, c[2] / 255, c[3] / 255, c[4] / 255)
end

-- How far the first point past x is, in points[from..to]; to + 1 with none.
local function upper_bound(points, from, to, x)
    for i = from, to do
        if x < points[i].x then return i end
    end
    return to + 1
end

-- The value at x: `at`, the point that has it, or how to work it out from two or four.
local function place(points, kind, x)
    local n = getn(points)
    if kind == 3 and n >= 4 then
        local i = upper_bound(points, 2, n - 1, x)
        if i == 2 then return points[2] end
        if i == n then return points[n - 1] end
        return nil, i
    end
    local i = upper_bound(points, 1, n, x)
    if i == 1 then return points[1] end
    if i == n + 1 then return points[n] end
    if kind == 1 then return points[i - 1] end
    return nil, i
end

local function between(points, kind, i, x, value)
    local a, b = points[i - 1], points[i]
    local dx, va, vb = b.x - a.x, value(a), value(b)
    if kind == 3 and getn(points) >= 4 then
        if dx <= 0 then return va end
        local v0, v3, t = value(points[i - 2]), value(points[i + 1]), (x - a.x) / dx
        return ((1.5 * va - 0.5 * v0 - 1.5 * vb + 0.5 * v3) * t + (v0 - 2.5 * va + 2 * vb - 0.5 * v3)) * t * t
            + (0.5 * vb - 0.5 * v0) * t + va
    end
    if dx <= 0 then return vb end
    if kind == 0 then return (x - a.x) / dx * (vb - va) + va end
    return (1 - math.cos((x - a.x) / dx * math.pi)) * 0.5 * (vb - va) + va
end

local function scalar_value(p) return p.y end
local function scalar_at(self, x)
    local points = self.__points
    local n = getn(points)
    if n == 0 then return 0 end
    if n == 1 then return points[1].y end
    local at, i = place(points, self.__type, x)
    if at then return at.y end
    return between(points, self.__type, i, x, scalar_value)
end

local CLEAR = { 0, 0, 0, 0 }
local function color_at(self, x)
    local points = self.__points
    local n = getn(points)
    if n == 0 then return CLEAR end
    if n == 1 then return points[1].y end
    local at, i = place(points, self.__type, x)
    if at then return at.y end
    local out = {}
    for c = 1, 4 do
        local v = between(points, self.__type, i, x, function(p) return p.y[c] / 255 end)
        -- To the nearest byte, wrapped as the client's cast wraps it.
        out[c] = math.mod(floor(v * 255 + 0.5) + 65536, 256)
    end
    return out
end

local Scalar, Color = {}, {}
local SCALAR, COLOR = { __index = Scalar }, { __index = Color }

local function new(meta)
    return setmetatable({ __points = {}, __type = 0 }, meta)
end

local function install(class, meta, name, read_value, push_point)
    local function own(self, usage)
        if type(self) ~= "table" or getmetatable(self) ~= meta then error(usage, 3) end
        return self
    end
    local function too_many(method)
        error(name .. ":" .. method .. "(): attempted to assign too many points to a curve (expected no more than "
            .. MAX_POINTS .. " points)", 3)
    end

    function class.AddPoint(self, x, y)
        local usage = "Usage: self:AddPoint(point)"
        local points = own(self, usage).__points
        local p = { x = finite(x, usage, 2), y = read_value(y, usage, 2) }
        local n = getn(points)
        if n >= MAX_POINTS then too_many("AddPoint") end
        local at = 1
        while at <= n and points[at].x < p.x do at = at + 1 end
        table.insert(points, at, p)
    end
    function class.SetPoints(self, list)
        local usage = "Usage: self:SetPoints(point)"
        own(self, usage)
        if type(list) ~= "table" then error(usage, 2) end
        local points, i = {}, 1
        while rawget(list, i) ~= nil do
            local e = rawget(list, i)
            if type(e) ~= "table" then error(usage, 2) end
            points[i] = { x = field(e, "x") or error(usage, 2), y = read_value(e.y, usage, 2) }
            i = i + 1
        end
        if i - 1 > MAX_POINTS then too_many("SetPoints") end
        table.sort(points, function(a, b) return a.x < b.x end)
        self.__points = points
    end
    function class.ClearPoints(self) own(self, "Usage: self:ClearPoints()").__points = {} end
    function class.SetToDefaults(self)
        own(self, "Usage: self:SetToDefaults()")
        self.__points, self.__type = {}, 0
    end
    function class.Copy(self)
        own(self, "Usage: local curve = self:Copy()")
        local copy = new(meta)
        copy.__type = self.__type
        for i = 1, getn(self.__points) do copy.__points[i] = self.__points[i] end
        return copy
    end
    function class.GetPointCount(self)
        return getn(own(self, "Usage: local count = self:GetPointCount()").__points)
    end
    function class.GetPoint(self, index)
        local usage = "Usage: local point = self:GetPoint(index)"
        local p = own(self, usage).__points[floor(finite(index, usage))]
        return p and push_point(p) or nil
    end
    function class.GetPoints(self)
        local out, points = {}, own(self, "Usage: local point = self:GetPoints()").__points
        for i = 1, getn(points) do out[i] = push_point(points[i]) end
        return out
    end
    function class.RemovePoint(self, index)
        local usage = "Usage: self:RemovePoint(index)"
        own(self, usage)
        index = floor(finite(index, usage))
        if not self.__points[index] then
            error(name .. ":RemovePoint(): attempted to remove an invalid curve point (index "
                .. (index - 1) .. " out of range)", 2)
        end
        table.remove(self.__points, index)
    end
    function class.GetType(self) return own(self, "Usage: local curveType = self:GetType()").__type end
    function class.SetType(self, kind)
        local usage = "Usage: self:SetType(type)"
        own(self, usage)
        kind = tonumber(kind)
        if not kind or kind ~= kind then error(usage, 2) end
        kind = kind < 0 and math.ceil(kind) or floor(kind)
        if kind < 0 or kind > 3 then error(usage, 2) end
        self.__type = kind
    end
    function class.HasSecretValues(self)
        own(self, "Usage: local hasSecretValues = self:HasSecretValues()")
        return false
    end
    return own
end

local own_scalar = install(Scalar, SCALAR, "LuaCurveObject",
    function(y, usage, level) return finite(y, usage, level + 1) end,
    function(p) return CreateVector2D(p.x, p.y) end)
local own_color = install(Color, COLOR, "LuaColorCurveObject",
    function(y, usage, level) return read_color(y, usage, level + 1) end,
    function(p) return { x = p.x, y = push_color(p.y) } end)

function Scalar.Evaluate(self, x)
    local usage = "Usage: local y = self:Evaluate(x)"
    return scalar_at(own_scalar(self, usage), finite(x, usage))
end
function Color.Evaluate(self, x)
    local usage = "Usage: local y = self:Evaluate(x)"
    return push_color(color_at(own_color(self, usage), finite(x, usage)))
end
function Color.EvaluateUnpacked(self, x)
    local usage = "Usage: local r, g, b, a = self:EvaluateUnpacked(x)"
    local c = color_at(own_color(self, usage), finite(x, usage))
    return c[1] / 255, c[2] / 255, c[3] / 255, c[4] / 255
end

function C_CurveUtil.CreateCurve() return new(SCALAR) end
function C_CurveUtil.CreateColorCurve() return new(COLOR) end

local function which(v, usage)
    if type(v) == "boolean" then return v end
    if type(v) == "number" then return v ~= 0 end
    error(usage, 3)
end
function C_CurveUtil.EvaluateColorFromBoolean(on, yes, no)
    local usage = "Usage: local value = C_CurveUtil.EvaluateColorFromBoolean(boolean, valueIfTrue, valueIfFalse)"
    on = which(on, usage)
    yes, no = read_color(yes, usage, 2), read_color(no, usage, 2)
    return push_color(on and yes or no)
end
function C_CurveUtil.EvaluateColorValueFromBoolean(on, yes, no)
    local usage = "Usage: local value = C_CurveUtil.EvaluateColorValueFromBoolean(boolean, valueIfTrue, valueIfFalse)"
    on = which(on, usage)
    if type(yes) ~= "number" or type(no) ~= "number" then error(usage, 2) end
    return byte(on and yes or no) / 255
end
-- 1.12 has no game curves: every one is 0, as an unknown id is.
function C_CurveUtil.EvaluateGameCurve(curveID, x)
    local usage = "Usage: local y = C_CurveUtil.EvaluateGameCurve(curveID, x)"
    finite(curveID, usage)
    finite(x, usage)
    return 0
end
-- A scalar curve's value at x, nil for anything else.
function __classicapi_scalar_at(curve, x)
    if type(curve) == "table" and getmetatable(curve) == SCALAR then return scalar_at(curve, x) end
end
