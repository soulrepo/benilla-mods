-- Item sounds and a sound's end (sound/ItemSound.cpp, sound/Play.cpp), the enums of the sound,
-- flight path and console functions, the seconds and abbreviating formatters
-- (text/SecondsFormatter.cpp, text/AbbreviatedNumberFormatter.cpp), and the model scene rows
-- (model/ModelInfo.cpp).

Enum = Enum or {}
C_StringUtil = C_StringUtil or {}
C_ModelInfo = C_ModelInfo or {}
local getn, floor, ceil, format = table.getn, math.floor, math.ceil, string.format
local HUGE = 1 / 0

Enum.ItemSoundType = { Pickup = 0, Drop = 1, Use = 2, Close = 3 }
Enum.FlightPathFaction = { Neutral = 0, Horde = 1, Alliance = 2 }
Enum.FlightPathState = { Current = 0, Reachable = 1, Unreachable = 2 }
Enum.ConsoleCommandType = { Cvar = 0, Command = 1, Macro = 2, Script = 3 }
Enum.ConsoleCategory = {
    Debug = 0, Graphics = 1, Console = 2, Combat = 3, Game = 4, Default = 5, Net = 6, Sound = 7,
    Gm = 8, Reveal = 9, None = 10,
}
Enum.SecondsFormatterAbbreviation = { None = 0, Truncate = 1, OneLetter = 2 }
Enum.SecondsFormatterInterval = { Seconds = 0, Minutes = 1, Hours = 2, Days = 3 }
Enum.SecondsFormatterIntervalWhitespace = { Preserve = 0, Strip = 1, StripIgnoreLocale = 2 }
Enum.ModelSceneSetting = { AlignLightToOrbitDelta = 1 }
Enum.ModelSceneType = {
    MountJournal = 0, PetJournalCard = 1, ShopCard = 2, EncounterJournal = 3, PetJournalLoadout = 4,
    ArtifactTier2 = 5, ArtifactTier2ForgingScene = 6, ArtifactTier2SlamEffect = 7,
    CommentatorVictoryFanfare = 8, ArtifactRelicTalentEffect = 9, PvPWarModeOrb = 10,
    PvPWarModeFire = 11, PartyPose = 12, AzeriteItemLevelUpToast = 13, AzeritePowers = 14,
    AzeriteRewardGlow = 15,
}
Enum.UIModelSceneActorFlag = {
    Deprecated1 = 1, UseCenterForOriginX = 2, UseCenterForOriginY = 4, UseCenterForOriginZ = 8,
}
Enum.UIModelSceneContext = { None = -1, PerksProgram = 0 }
Enum.UIModelSceneFlags = { SheatheWeapon = 1, HideWeapon = 2, Autodress = 4, NoCameraSpin = 8 }

-- ── SOUNDKIT_FINISHED ───────────────────────────────────────────────────────────────────────

local watch = CreateFrame("Frame")
watch:Hide()
watch:SetScript("OnUpdate", function()
    local ended, more = __classicapi_sounds_ended()
    if not more then watch:Hide() end
    for i = 1, getn(ended) do __classicapi_fire("SOUNDKIT_FINISHED", ended[i]) end
end)
-- A play may ask for the event; the frame rests again once none waits for it.
local function watched(play)
    return function(...)
        watch:Show()
        return play(unpack(arg, 1, arg.n))
    end
end
C_Sound.PlaySound, C_Sound.PlaySoundWithOptions = watched(C_Sound.PlaySound), watched(C_Sound.PlaySoundWithOptions)
PlaySound = watched(PlaySound)

-- ── Formatters ──────────────────────────────────────────────────────────────────────────────

local function gstr(name)
    local v = getglobal(name)
    return type(v) == "string" and v or ""
end
local function bad(arg, usage, why)
    error("bad argument #" .. arg .. " to '?' (" .. (why and (why .. " - ") or "") .. usage .. ")", 0)
end
local function finite(v, arg, usage)
    if type(v) == "string" then v = tonumber(v) end
    if type(v) ~= "number" then bad(arg, usage) end
    if v ~= v or v == HUGE or v == -HUGE then bad(arg, usage, "must be a finite number") end
    return v
end
local function trunc(v) return v < 0 and ceil(v) or floor(v) end

local states = setmetatable({}, { __mode = "k" })
local next_id = 0
-- A class of formatters: a userdata each, its state out of reach.
local function class(name, methods)
    return function(state)
        local obj = newproxy(true)
        local mt = getmetatable(obj)
        next_id = next_id + 1
        local text = name .. ": " .. format("%08X", next_id)
        mt.__index, mt.__metatable = methods, false
        mt.__tostring = function() return text end
        states[obj] = state
        state.class = name
        return obj
    end
end
local function of(self, name, usage)
    local st = states[self]
    if not st or st.class ~= name then bad(1, usage) end
    return st
end

local SECONDS = "SecondsFormatter"
local Seconds = {}
local UNITS = {
    [0] = { 1, "D_SECONDS", "SECONDS_ABBR", "SECOND_ONELETTER_ABBR" },
    { 60, "D_MINUTES", "MINUTES_ABBR", "MINUTE_ONELETTER_ABBR" },
    { 3600, "D_HOURS", "HOURS_ABBR", "HOUR_ONELETTER_ABBR" },
    { 86400, "D_DAYS", "DAYS_ABBR", "DAY_ONELETTER_ABBR" },
}
local function reset(st)
    st.approx, st.millis, st.abbr, st.strip = 0, 0, 0, 0
    st.upIntervals, st.upLast, st.lower = false, false, false
    -- Each a value or a curve.
    st.max, st.min, st.count = { value = 3 }, { value = 0 }, { value = 2 }
end

-- `value` in every spec of the format one of `kinds` ends, all else as it is.
local function format_one(fmt, kinds, value)
    local out, i, n = "", 1, string.len(fmt)
    while i <= n do
        local c = string.sub(fmt, i, i)
        if c ~= "%" then
            local stop = string.find(fmt, "%", i, true) or n + 1
            out, i = out .. string.sub(fmt, i, stop - 1), stop
        elseif string.sub(fmt, i + 1, i + 1) == "%" then
            out, i = out .. "%", i + 2
        else
            local _, last = string.find(fmt, "^%%[-+ #0]*[%d%.]*", i)
            local kind = string.sub(fmt, last + 1, last + 1)
            if kind == "" or not string.find(kinds, kind, 1, true) then
                out, i = out .. c, i + 1
            else
                out, i = out .. format(string.sub(fmt, i, last + 1), value), last + 2
            end
        end
    end
    return out
end
-- Lower case, in the Latin-1 and Cyrillic letters too.
local function lower_utf8(s)
    return (string.gsub(string.lower(s), "([\195\208\209])([\128-\191])", function(a, b)
        local cp = (string.byte(a) - 192) * 64 + string.byte(b) - 128
        if (cp >= 192 and cp <= 222 and cp ~= 215) or (cp >= 1040 and cp <= 1071) then
            cp = cp + 32
        elseif cp >= 1024 and cp <= 1039 then
            cp = cp + 80
        end
        return string.char(192 + floor(cp / 64), 128 + math.mod(cp, 64))
    end))
end
local function unit_text(st, count, unit, abbr)
    local fmt = gstr(UNITS[unit][abbr + 2])
    if st.lower then fmt = lower_utf8(fmt) end
    local locale = GetLocale()
    if (st.strip == 1 and locale ~= "deDE" and locale ~= "ruRU") or st.strip == 2 then
        fmt = string.gsub(fmt, " ", "")
    end
    return format_one(fmt, "diouxXc", count)
end
local function byte_at(setting, x)
    if not setting.curve then return setting.value end
    local v = __classicapi_scalar_at(setting.curve, x)
    if not (v >= -2147483648 and v < 2147483648) then return 0 end
    v = math.mod(trunc(v), 256)
    return v < 0 and v + 256 or v
end
local function interval_at(setting, x)
    local v = byte_at(setting, x)
    return v <= 3 and v or 0
end
local function zero_text(st, abbr) return unit_text(st, 0, interval_at(st.min, 0), abbr) end
local function seconds_text(st, seconds, abbr)
    if seconds < st.millis then return format_one(gstr("COOLDOWN_DURATION_TEN_SEC"), "eEfgG", seconds) end
    local x = ceil(seconds)
    if x <= 0 then return zero_text(st, abbr) end
    local min, max = interval_at(st.min, x), interval_at(st.max, x)
    if min >= max then max = min end
    if x < st.approx then
        local u = min > 1 and min or 1
        while u ~= max and u < 3 and UNITS[u + 1][1] < x do u = u + 1 end
        return format_one(gstr("LESS_THAN_OPERAND"), "s", unit_text(st, ceil(x / UNITS[u][1]), u, abbr))
    end
    local n, placed, rem = byte_at(st.count, x), 0, x
    local counts = { [0] = 0, 0, 0, 0 }
    if n ~= 0 then
        local u = max
        while true do
            local size = UNITS[u][1]
            if rem >= size then
                placed = placed + 1
                local q = rem / size
                counts[u] = (st.upLast and (u == min or placed == n)) and ceil(q) or floor(q)
                rem = math.mod(rem, size)
            end
            if u == min or placed >= n then break end
            u = u - 1
        end
    end
    if st.upIntervals then
        for i = 0, 2 do
            -- As the client has it: against the unit's own seconds.
            if counts[i] == UNITS[i][1] then counts[i + 1], counts[i] = counts[i + 1] + 1, 0 end
        end
    end
    local out, delimiter = "", gstr("TIME_UNIT_DELIMITER")
    for u = 3, 0, -1 do
        if counts[u] > 0 then
            if out ~= "" then out = out .. delimiter end
            out = out .. unit_text(st, counts[u], u, abbr)
        end
    end
    return out ~= "" and out or zero_text(st, abbr)
end

-- An enum byte: a number, cut to its low byte, up to max.
local function enum(v, arg, max, usage, default)
    if v == nil and default then return default end
    if type(v) ~= "number" or not (v > -2147483649 and v < 2147483648) then bad(arg, usage) end
    v = math.mod(trunc(v), 256)
    if v < 0 then v = v + 256 end
    if v > max then bad(arg, usage) end
    return v
end

function Seconds.Format(self, seconds, abbreviation)
    local usage = "Usage: local formattedSeconds = self:Format(seconds [, abbreviation])"
    local st = of(self, SECONDS, usage)
    seconds = finite(seconds, 2, usage)
    return seconds_text(st, seconds, enum(abbreviation, 3, 2, usage, st.abbr))
end
function Seconds.FormatNumber(self, number)
    local usage = "Usage: local formatted = self:FormatNumber(number)"
    local st = of(self, SECONDS, usage)
    return seconds_text(st, finite(number, 2, usage), st.abbr)
end
function Seconds.FormatZero(self, abbreviation)
    local usage = "Usage: local formattedSeconds = self:FormatZero([abbreviation])"
    local st = of(self, SECONDS, usage)
    return zero_text(st, enum(abbreviation, 2, 2, usage, st.abbr))
end
function Seconds.CanApproximate(self, seconds)
    local usage = "Usage: local canApproximate = self:CanApproximate(seconds)"
    local st = of(self, SECONDS, usage)
    seconds = finite(seconds, 2, usage)
    return seconds > 0 and seconds < st.approx
end
function Seconds.Reset(self) reset(of(self, SECONDS, "Usage: self:Reset()")) end

for _, g in ipairs({
    { "GetApproximationSeconds", "approx", "approximationSeconds" },
    { "GetMillisecondsThreshold", "millis", "threshold" },
    { "GetConvertToLower", "lower", "convert" },
    { "CanRoundUpIntervals", "upIntervals", "canRound" },
    { "CanRoundUpLastUnit", "upLast", "canRound" },
    { "GetDefaultAbbreviation", "abbr", "abbreviation" },
    { "GetStripIntervalWhitespace", "strip", "strip" },
}) do
    local field, usage = g[2], "Usage: local " .. g[3] .. " = self:" .. g[1] .. "()"
    Seconds[g[1]] = function(self) return of(self, SECONDS, usage)[field] end
end
for _, s in ipairs({
    { "SetApproximationSeconds", "approx", "seconds" },
    { "SetMillisecondsThreshold", "millis", "threshold" },
}) do
    local field, usage = s[2], "Usage: self:" .. s[1] .. "(" .. s[3] .. ")"
    Seconds[s[1]] = function(self, v) of(self, SECONDS, usage)[field] = finite(v, 2, usage) end
end
for _, s in ipairs({
    { "SetCanRoundUpIntervals", "upIntervals", "canRound" },
    { "SetCanRoundUpLastUnit", "upLast", "canRound" },
    { "SetConvertToLower", "lower", "convert" },
}) do
    local field, usage = s[2], "Usage: self:" .. s[1] .. "(" .. s[3] .. ")"
    Seconds[s[1]] = function(self, v)
        local st = of(self, SECONDS, usage)
        if v == nil then bad(2, usage) end
        st[field] = v and v ~= 0 and true or false
    end
end
for _, s in ipairs({
    { "SetDefaultAbbreviation", "abbr", "abbreviation" },
    { "SetStripIntervalWhitespace", "strip", "strip" },
}) do
    local field, usage = s[2], "Usage: self:" .. s[1] .. "(" .. s[3] .. ")"
    Seconds[s[1]] = function(self, v) of(self, SECONDS, usage)[field] = enum(v, 2, 2, usage) end
end
for _, s in ipairs({
    { "DesiredUnitCount", "count", "count", byte_at },
    { "MaxInterval", "max", "interval", interval_at },
    { "MinInterval", "min", "interval", interval_at },
}) do
    local name, field, word, eval = s[1], s[2], s[3], s[4]
    local evalUsage = "Usage: local " .. word .. " = self:Evaluate" .. name .. "(seconds)"
    Seconds["Evaluate" .. name] = function(self, seconds)
        local st = of(self, SECONDS, evalUsage)
        return eval(st[field], finite(seconds, 2, evalUsage))
    end
    Seconds["Get" .. name] = function(self)
        local set = of(self, SECONDS, "Usage: local " .. word .. " = self:Get" .. name .. "()")[field]
        if set.curve then return nil end
        return set.value
    end
    Seconds["Get" .. name .. "Curve"] = function(self)
        return of(self, SECONDS, "Usage: local curve = self:Get" .. name .. "Curve()")[field].curve
    end
    local setUsage = "Usage: self:Set" .. name .. "(" .. word .. ")"
    Seconds["Set" .. name] = function(self, v)
        local st = of(self, SECONDS, setUsage)
        if field == "count" then
            v = finite(v, 2, setUsage)
            if not (v >= 0 and v <= 255) then bad(2, setUsage, "outside of expected range 0 to 255") end
            v = floor(v)
        else
            v = enum(v, 2, 3, setUsage)
        end
        st[field] = { value = v }
    end
    local curveUsage = "Usage: self:Set" .. name .. "Curve(curve)"
    Seconds["Set" .. name .. "Curve"] = function(self, curve)
        local st = of(self, SECONDS, curveUsage)
        if not __classicapi_scalar_at(curve, 0) then bad(2, curveUsage) end
        st[field] = { value = st[field].value, curve = curve }
    end
end
local new_seconds = class(SECONDS, Seconds)
function C_StringUtil.CreateSecondsFormatter()
    local st = {}
    reset(st)
    return new_seconds(st)
end

local ABBREVIATED = "AbbreviatedNumberFormatter"
local Abbreviated = {}
local new_abbreviated = class(ABBREVIATED, Abbreviated)

local function read_break(t, arg, usage)
    local function number(key)
        local v = t[key]
        if type(v) == "string" then v = tonumber(v) end
        if type(v) ~= "number" then bad(arg, "Current Field: [" .. key .. "], " .. usage) end
        if v ~= v or v == HUGE or v == -HUGE then
            bad(arg, "Current Field: [" .. key .. "], must be a finite number - " .. usage)
        end
        return v
    end
    local b = { breakpoint = number("breakpoint") }
    b.abbreviation = t.abbreviation
    if type(b.abbreviation) == "number" then b.abbreviation = tostring(b.abbreviation) end
    if type(b.abbreviation) ~= "string" then bad(arg, "Current Field: [abbreviation], " .. usage) end
    b.significandDivisor, b.fractionDivisor = number("significandDivisor"), number("fractionDivisor")
    b.abbreviationIsGlobal = true
    if t.abbreviationIsGlobal ~= nil then b.abbreviationIsGlobal = t.abbreviationIsGlobal and true or false end
    return b
end
local function check_break(b, method)
    local what = not (b.breakpoint > 0) and "Breakpoint"
        or not (b.significandDivisor > 0) and "Significand Divisor"
        or not (b.fractionDivisor > 0) and "Fraction Divisor"
    if what then
        error(ABBREVIATED .. ":" .. method .. "(): Invalid " .. what .. " - must be greater than zero and finite", 0)
    end
end
local function put_break(list, b)
    local at, n = 1, getn(list)
    while at <= n and list[at].breakpoint >= b.breakpoint do at = at + 1 end
    table.insert(list, at, b)
end
local function copy_breaks(list)
    local out = {}
    for i = 1, getn(list) do
        out[i] = {}
        for k, v in pairs(list[i]) do out[i][k] = v end
    end
    return out
end

function Abbreviated.FormatNumber(self, number)
    local usage = "Usage: local formatted = self:FormatNumber(number)"
    local st = of(self, ABBREVIATED, usage)
    local value = finite(number, 2, usage)
    for i = 1, getn(st.list) do
        local b = st.list[i]
        if b.breakpoint <= value then
            -- Every breakpoint is above 0, so the value is, and its floor is the cut.
            local q = floor(value / b.significandDivisor)
            local label = b.abbreviationIsGlobal and gstr(b.abbreviation) or b.abbreviation
            return format("%.14g", q / b.fractionDivisor) .. label
        end
    end
    return format("%.14g", value)
end
function Abbreviated.AddBreakpoint(self, breakpoint)
    local usage = "Usage: self:AddBreakpoint(breakpoint)"
    local st = of(self, ABBREVIATED, usage)
    if type(breakpoint) ~= "table" then bad(2, usage) end
    local b = read_break(breakpoint, 2, usage)
    check_break(b, "AddBreakpoint")
    put_break(st.list, b)
end
function Abbreviated.SetBreakpoints(self, breakpoints)
    local usage = "Usage: self:SetBreakpoints(breakpoints)"
    local st = of(self, ABBREVIATED, usage)
    if type(breakpoints) ~= "table" then bad(2, usage) end
    local read, i = {}, 1
    while rawget(breakpoints, i) ~= nil do
        local e = rawget(breakpoints, i)
        if type(e) ~= "table" then bad(3, usage) end
        read[i] = read_break(e, 3, usage)
        i = i + 1
    end
    local list = {}
    for k = 1, i - 1 do check_break(read[k], "SetBreakpoints") end
    for k = 1, i - 1 do put_break(list, read[k]) end
    st.list = list
end
function Abbreviated.ClearBreakpoints(self)
    of(self, ABBREVIATED, "Usage: self:ClearBreakpoints()").list = {}
end
function Abbreviated.ResetBreakpoints(self)
    of(self, ABBREVIATED, "Usage: self:ResetBreakpoints()").list = C_StringUtil.GetDefaultAbbreviationBreakpoints()
end
function Abbreviated.GetBreakpoints(self)
    return copy_breaks(of(self, ABBREVIATED, "Usage: local breakpoints = self:GetBreakpoints()").list)
end
function Abbreviated.Copy(self)
    return new_abbreviated({ list = copy_breaks(of(self, ABBREVIATED, "Usage: local copy = self:Copy()").list) })
end
function C_StringUtil.CreateAbbreviatedNumberFormatter()
    return new_abbreviated({ list = C_StringUtil.GetDefaultAbbreviationBreakpoints() })
end

-- ── C_ModelInfo ─────────────────────────────────────────────────────────────────────────────

local SCENES, CAMERAS, ACTORS, DISPLAYS = __CAPI_SCENES, __CAPI_CAMERAS, __CAPI_ACTORS, __CAPI_ACTORDISPLAYS
local function row(rows, id, usage)
    id = finite(id, 1, usage)
    if id < 0 or id > 4294967295 then bad(1, usage, "outside of expected range 0 to 4294967295") end
    id = floor(id)
    for i = 1, getn(rows) do
        if rows[i][1] == id then return rows[i] end
    end
end
local function ids_of(rows, scene)
    local out, n = {}, 0
    for i = 1, getn(rows) do
        if rows[i][2] == scene then
            n = n + 1
            out[n] = rows[i][1]
        end
    end
    return out
end
local function vector(v)
    if CreateVector3D then return CreateVector3D(v[1], v[2], v[3]) end
    return { x = v[1], y = v[2], z = v[3] }
end
local function has(flags, bit) return math.mod(floor(flags / bit), 2) == 1 end
local function above0(v) if v > 0 then return v end end

function C_ModelInfo.GetModelSceneInfoByID(id)
    local s = row(SCENES, id, "Usage: local modelSceneType, modelCameraIDs, modelActorsIDs, flags = C_ModelInfo.GetModelSceneInfoByID(modelSceneID)")
    if s then return s[2], ids_of(CAMERAS, s[1]), ids_of(ACTORS, s[1]), s[3] end
end
function C_ModelInfo.GetModelSceneCameraInfoByID(id)
    local c = row(CAMERAS, id, "Usage: local modelSceneCameraInfo = C_ModelInfo.GetModelSceneCameraInfoByID(modelSceneCameraID)")
    if not c then return end
    return {
        modelSceneCameraID = c[1], scriptTag = c[3], cameraType = "OrbitCamera", target = vector(c[4]),
        yaw = c[5], pitch = c[6], roll = c[7],
        zoomDistance = c[8], minZoomDistance = c[9], maxZoomDistance = c[10],
        zoomedTargetOffset = vector(c[11]), zoomedYawOffset = c[12], zoomedPitchOffset = c[13],
        zoomedRollOffset = c[14], flags = c[15],
    }
end
function C_ModelInfo.GetModelSceneActorInfoByID(id)
    local a = row(ACTORS, id, "Usage: local actorInfo = C_ModelInfo.GetModelSceneActorInfoByID(modelActorID)")
    if not a then return end
    return {
        modelActorID = a[1], scriptTag = a[3], position = vector(a[4]), yaw = a[5], pitch = a[6], roll = a[7],
        normalizeScaleAggressiveness = above0(a[8]), useCenterForOriginX = has(a[9], 2),
        useCenterForOriginY = has(a[9], 4), useCenterForOriginZ = has(a[9], 8),
        modelActorDisplayID = above0(a[10]),
    }
end
function C_ModelInfo.GetModelSceneActorDisplayInfoByID(id)
    local d = row(DISPLAYS, id, "Usage: local actorDisplayInfo = C_ModelInfo.GetModelSceneActorDisplayInfoByID(modelActorDisplayID)")
    if not d then return end
    return {
        animation = d[2], animationVariation = d[3], animSpeed = d[4], animationKitID = above0(d[5]),
        spellVisualKitID = above0(d[6]), alpha = d[7], scale = d[8],
    }
end
-- These four only check what they are given.
local function active(actor, withID, usage)
    return function(object, id)
        local ok = type(object) == "table" and type(object.GetObjectType) == "function"
            and object:GetObjectType() == (actor and "ModelSceneActor" or "ModelScene")
        if not ok then bad(1, usage) end
        if withID then
            id = finite(id, 2, usage)
            if id < 0 or id > 4294967295 then bad(2, usage, "outside of expected range 0 to 4294967295") end
        end
    end
end
C_ModelInfo.AddActiveModelScene =
    active(false, true, "Usage: C_ModelInfo.AddActiveModelScene(modelSceneFrame, modelSceneID)")
C_ModelInfo.AddActiveModelSceneActor =
    active(true, true, "Usage: C_ModelInfo.AddActiveModelSceneActor(modelSceneFrameActor, modelSceneActorID)")
C_ModelInfo.ClearActiveModelScene =
    active(false, false, "Usage: C_ModelInfo.ClearActiveModelScene(modelSceneFrame)")
C_ModelInfo.ClearActiveModelSceneActor =
    active(true, false, "Usage: C_ModelInfo.ClearActiveModelSceneActor(modelSceneFrameActor)")
