-- Script profiling, the addon profiler, addon load facts, the remembered players
-- (profile/*.cpp, addons/LoadError.cpp, addons/LocalTable.cpp, player/Info.cpp).
local function ns(name)
    local t = getglobal(name)
    if type(t) ~= "table" then t = {} setglobal(name, t) end
    return t
end

__classicapi_script_profile(GetCVar("scriptProfile") == "1")

local function flag(v) if v == nil then return true end return v and v ~= 0 and true or false end

function GetFunctionCPUUsage(fn, includeSubroutines)
    if type(fn) ~= "function" then
        error("Usage: GetFunctionCPUUsage(function[, includeSubroutines])", 2)
    end
    return __classicapi_function_time(fn, flag(includeSubroutines))
end

function GetFrameCPUUsage(frame, includeChildren)
    if type(frame) ~= "table" then error("Usage: GetFrameCPUUsage(frame[, includeChildren])", 2) end
    if type(frame.GetObjectType) ~= "function" then
        error("GetFrameCPUUsage(): Couldn't find 'this' in frame object", 2)
    end
    local t = frame:GetObjectType()
    if t == "Texture" or t == "FontString" or t == "Font" then
        error("GetFrameCPUUsage(): Wrong object type, expected frame", 2)
    end
    return __classicapi_frame_time(frame, flag(includeChildren))
end

function GetScriptCPUUsage()
    local all = __classicapi_script_time()
    return all
end
function GetEventCPUUsage()
    local _, events, signals = __classicapi_script_time()
    return events, signals
end

do
    local P = ns("C_AddOnProfiler")
    local function metric(v, usage)
        v = tonumber(v)
        if not v or v ~= math.floor(v) or v < 0 or v > 11 then error(usage, 3) end
        return v
    end
    function P.IsEnabled() return true end
    function P.GetTicksPerSecond() return 1000000000 end
    function P.GetAddOnMetric(name, m)
        local usage = "Usage: local result = C_AddOnProfiler.GetAddOnMetric(name, metric)"
        if type(name) ~= "string" and type(name) ~= "number" then error(usage, 2) end
        return __classicapi_prof("addon", metric(m, usage), name)
    end
    function P.GetApplicationMetric(m)
        return __classicapi_prof("application",
            metric(m, "Usage: local result = C_AddOnProfiler.GetApplicationMetric(metric)"))
    end
    function P.GetOverallMetric(m)
        return __classicapi_prof("overall",
            metric(m, "Usage: local result = C_AddOnProfiler.GetOverallMetric(metric)"))
    end
    function P.GetTopKAddOnsForMetric(m, k)
        local usage = "Usage: local results = C_AddOnProfiler.GetTopKAddOnsForMetric(metric, k)"
        m = metric(m, usage)
        k = tonumber(k)
        if not k then error(usage, 2) end
        return __classicapi_prof_top(m, k)
    end
    __classicapi_register_cvar("addonPerformanceMsgWarning", "0")
    local ticker = CreateFrame("Frame")
    ticker:SetScript("OnUpdate", function()
        __classicapi_prof_tick(arg1, __classicapi_in_encounter() and true or false)
    end)
end

do
    local A = ns("C_AddOns")
    A.DoesAddOnHaveLoadError = __classicapi_load_error
    A.IsAddOnDefaultEnabled = __classicapi_default_enabled
    function A.GetAddOnLocalTable(name)
        local folder = __classicapi_table_allowed(name)
        if folder then return __classicapi_addon_table(folder) end
    end
end

-- GetPlayerInfoByGUID(guid) and C_PlayerCache.GetPlayerInfoByName(name).
do
    local P = ns("C_PlayerCache")
    local nearby, seen = GetPlayerInfoByGUID, P.GetPlayerInfoByName
    local function info(guid)
        local class, race, sex, name, realm = __classicapi_player(guid)
        if not class then return end
        local c = C_CreatureInfo.GetClassInfo(class)
        local r = C_CreatureInfo.GetRaceInfo(race)
        return c and c.className or "", c and c.classFile or "", r and r.raceName or "",
            r and r.clientFileString or "", sex + 2, name, realm
    end
    function GetPlayerInfoByGUID(guid)
        if type(guid) ~= "string" and type(guid) ~= "number" then
            error("Usage: GetPlayerInfoByGUID(\"0x...\")", 2)
        end
        __classicapi_player_request(guid)
        local a, b, c, d, e, f, g = info(guid)
        if a then return a, b, c, d, e, f, g end
        return nearby(guid)
    end
    P.GetPlayerInfoByGUID = GetPlayerInfoByGUID
    function P.GetPlayerInfoByName(name)
        if type(name) ~= "string" and type(name) ~= "number" then return end
        name = tostring(name)
        local guid = __classicapi_player_named(name)
        if guid then
            local a, b, c, d, e, f, g = info(guid)
            if a then return a, b, c, d, e, f, g, guid end
        end
        return seen(name)
    end
    -- RememberPlayer(guid, name[-realm], class [, race [, sex]])
    local classes, races
    local function id_of(list, token)
        return list[string.upper(token)] or 0
    end
    function P.RememberPlayer(guid, name, class, race, sex)
        if not P.IsEnabled() then return false end
        local function text(v) return type(v) == "string" or type(v) == "number" end
        if not (text(guid) and text(name) and text(class)) then
            error("Usage: C_PlayerCache.RememberPlayer(\"guid\", \"name\", \"class\" [, \"race\" [, sex]])", 2)
        end
        if not classes then
            classes, races = {}, {}
            for i = 1, 16 do
                local c, r = C_CreatureInfo.GetClassInfo(i), C_CreatureInfo.GetRaceInfo(i)
                if c then classes[string.upper(c.classFile)] = i end
                if r then races[string.upper(r.clientFileString)] = i end
            end
        end
        local s = tonumber(sex)
        if not s or s < 0 or s > 1 then s = 0 end
        return __classicapi_player_remember(guid, name, id_of(classes, class),
            text(race) and id_of(races, race) or 0, math.floor(s))
    end
end
