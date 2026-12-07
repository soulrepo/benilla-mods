-- UnitXP_SP3's UnitXP(command, ...) over the stock UnitXP(unit). A call whose first argument is
-- one of the mod's command words is the mod's; anything else is the stock experience getter.
-- The geometry comes from the app's per-frame board (ui/mod.rs).

local stock = UnitXP
local BUILD_STAMP = 1786777259 -- the "coffTimeDateStamp" this surface answers to

local settings = {
    farRange = 41, rangeCone = 2.2, inCombatFilter = true,
    FPScap = 0, backgroundFPScap = 0,
}

-- ── Targeting ────────────────────────────────────────────────────────────────────────────────

local function eligible(u, needs_sight, cone)
    local g = u.guid
    if UnitIsDead(g) or not UnitCanAttack("player", g) then return false end
    if not u.isPlayer and UnitPlayerControlled(g) then return false end
    if UnitCreatureType(g) == "Critter" and not UnitAffectingCombat(g) then return false end
    if u.view > cone then return false end
    if needs_sight and not u.inSight then return false end
    if settings.inCombatFilter and not u.isPlayer and UnitAffectingCombat("player")
        and not UnitAffectingCombat(g) then
        return false
    end
    return true
end

local function current_target()
    if not UnitExists("target") then return nil end
    return UnitGUID and UnitGUID("target") or nil
end

-- The unit after `current` in `list` sorted by `key` (reversed when `back`), wrapping; the first
-- when `current` is not in it.
local function step(current, list, back, key)
    table.sort(list, function(a, b)
        if back then return key(a) > key(b) end
        return key(a) < key(b)
    end)
    for i, u in ipairs(list) do
        if u.guid == current then return (list[i + 1] or list[1]).guid end
    end
    return list[1] and list[1].guid
end

-- nearest by the centre distance, as the mod's nearestEnemy and worldBoss measure it
local function nearest_of(list)
    local best
    for _, u in ipairs(list) do
        if not best or u.center < best.center then best = u end
    end
    return best and best.guid
end

local function trim(list, n)
    table.sort(list, function(a, b) return a.distance < b.distance end)
    while table.getn(list) > n do table.remove(list) end
    return list
end

local MARK_ICONS = 8

local function target_mode(sub, arg)
    if sub == "farRange" then
        local n = tonumber(arg)
        if n and n > 25 and n < 61 then settings.farRange = n end
        return settings.farRange
    elseif sub == "rangeCone" then
        local n = tonumber(arg)
        if n and n > 1.99 then settings.rangeCone = n end
        return settings.rangeCone
    elseif sub == "enableInCombatFilter" or sub == "disableInCombatFilter" then
        settings.inCombatFilter = sub == "enableInCombatFilter"
        return settings.inCombatFilter
    end

    local back = string.find(sub, "^previous") ~= nil
    local mode
    if sub == "nearestEnemy" then mode = "nearest"
    elseif sub == "mostHP" then mode = "mostHP"
    elseif sub == "worldBoss" then mode = "boss"
    elseif sub == "nextEnemyInCycle" or sub == "previousEnemyInCycle" then mode = "cycle"
    elseif sub == "nextEnemyConsideringDistance" or sub == "previousEnemyConsideringDistance" then mode = "banded"
    elseif sub == "nextMarkedEnemyInCycle" or sub == "previousMarkedEnemyInCycle" then mode = "marked"
    else return nil end

    local far = settings.farRange
    local cone = (math.pi / 2) / settings.rangeCone
    local needs_sight = mode == "nearest" or mode == "mostHP" or mode == "cycle"
    local current = current_target()
    local pool = {}
    for _, u in ipairs(__unitxp_units()) do
        if eligible(u, needs_sight, cone) then table.insert(pool, u) end
    end

    if (mode == "cycle" or mode == "banded") and not current then
        local near = {}
        for _, u in ipairs(pool) do
            if u.inSight and u.distance <= far then table.insert(near, u) end
        end
        pool, mode = near, "nearest"
    end

    local pick
    if mode == "nearest" then
        pick = nearest_of(pool)
    elseif mode == "mostHP" then
        local best
        for _, u in ipairs(pool) do
            if u.center <= far then
                local hp = UnitHealth(u.guid) or 0
                if not best or hp > best.hp then best = { guid = u.guid, hp = hp } end
            end
        end
        pick = best and best.guid
    elseif mode == "boss" then
        local bosses = {}
        for _, u in ipairs(pool) do
            if UnitClassification(u.guid) == "worldboss" then table.insert(bosses, u) end
        end
        local has_current = false
        for _, u in ipairs(bosses) do if u.guid == current then has_current = true end end
        if has_current then
            pick = step(current, bosses, false, function(u) return u.guid end)
        else
            pick = nearest_of(bosses)
        end
    elseif mode == "cycle" then
        local list = {}
        for _, u in ipairs(pool) do if u.distance <= far then table.insert(list, u) end end
        pick = step(current, list, back, function(u) return u.guid end)
    elseif mode == "banded" then
        local melee, charge, distant = {}, {}, {}
        for _, u in ipairs(pool) do
            if u.distance <= 8 then
                if u.inSight or u.melee < 5 then table.insert(melee, u) end
            elseif u.inSight and u.distance <= 25 then
                table.insert(charge, u)
            elseif u.inSight and u.distance < far then
                table.insert(distant, u)
            end
        end
        local band = melee
        if table.getn(band) == 0 then band = trim(charge, 3) end
        if table.getn(band) == 0 then band = trim(distant, 5) end
        pick = step(current, band, back, function(u) return u.guid end)
    elseif mode == "marked" then
        -- the order string's digits 1-8, highest priority first; skull down to star without one
        local order = {}
        if type(arg) == "string" then
            for i = 1, math.min(8, string.len(arg)) do
                local d = tonumber(string.sub(arg, i, i))
                if d and d >= 1 and d <= MARK_ICONS then table.insert(order, d) end
            end
        end
        if table.getn(order) == 0 then order = { 8, 7, 6, 5, 4, 3, 2, 1 } end
        local place = {}
        for i, m in ipairs(order) do place[m] = i end
        local list = {}
        for _, u in ipairs(pool) do
            local mark = GetRaidTargetIndex(u.guid)
            if mark and place[mark] then
                u.place = place[mark]
                table.insert(list, u)
            end
        end
        pick = step(current, list, back, function(u) return u.place end)
    end

    if not pick then return false end
    TargetUnit(pick)
    return true
end

-- ── The dispatcher ───────────────────────────────────────────────────────────────────────────
-- As dllmain.cpp's detoured_UnitXP: each command's values, bounds and defaults; a subcommand it
-- does not know answers nil, and a command it does not know is the stock UnitXP(unit).

-- Whether the mod's own drawing (combat text, debug text) is up: the second value some commands
-- give (scene_isEnabled).
local SCENE = true
local HALF_PI = math.pi / 2

local COMMANDS = {}
local STOCK = {} -- a command's answer that hands the call on to the stock UnitXP

COMMANDS["nop"] = function() return true end
COMMANDS["version"] = function(_, what)
    if what == "coffTimeDateStamp" then return BUILD_STAMP end
    if what == "additionalInformation" then return "benilla port" end
    return STOCK
end
COMMANDS["distanceBetween"] = function(n, a, b, meter)
    if n < 2 then return STOCK end
    return __unitxp_distance(a, b, n >= 3 and meter or nil)
end
COMMANDS["inSight"] = function(n, a, b)
    if n < 2 then return STOCK end
    return __unitxp_insight(a, b)
end
settings.behindThreshold = HALF_PI
COMMANDS["behind"] = function(n, a, b)
    if n < 2 then return STOCK end
    return __unitxp_behind(a, b, settings.behindThreshold)
end
COMMANDS["behindThreshold"] = function(n, sub, v)
    if sub == "set" and n >= 2 and tonumber(v) then
        settings.behindThreshold = math.min(math.max(tonumber(v), 0), math.pi)
    end
    return settings.behindThreshold
end
COMMANDS["gameLocale"] = function() return __unitxp_locale() end
-- benilla-octo: not UnitXP_SP3's; the positions the board holds.
COMMANDS["unitPosition"] = function(_, u) return __unitxp_position(u or "player") end
COMMANDS["cameraPosition"] = function() return __unitxp_camera() end
COMMANDS["target"] = function(_, sub, arg) return target_mode(sub, arg) end

-- FPScap(n) / backgroundFPScap(n): below 1 none (0), at most 500; anything but a number asks.
local function cap(key, v)
    v = tonumber(v)
    if v then
        if v < 1 then v = 0 elseif v > 500 then v = 500 else v = math.floor(v) end
        settings[key] = v
        __unitxp_fps(settings.FPScap, settings.backgroundFPScap)
    end
    return settings[key]
end
COMMANDS["FPScap"] = function(_, v) return cap("FPScap", v) end
COMMANDS["backgroundFPScap"] = function(_, v) return cap("backgroundFPScap", v) end

-- The on/off switches, each one boolean: "enable" and "disable" set it, anything else asks.
-- Remembered only: benilla does not draw what they switch.
local switches = {
    modernNameplateDistance = true, hideCritterNameplate = true, prioritizeTargetNameplate = false,
    prioritizeMarkedNameplate = false, nameplateCombatFilter = false,
    showInCombatNameplatesNearPlayer = false, cameraFollowTarget = false,
    cameraOrganicSmooth = true, cameraPinHeight = false, hideEXPtext = false,
}
for name in pairs(switches) do
    local key = name -- 5.0 shares loop variables: copy for the closure
    COMMANDS[key] = function(_, v)
        if v == "enable" then switches[key] = true elseif v == "disable" then switches[key] = false end
        return switches[key]
    end
end

-- combatTextSP3: the value set, then whether the mod draws; nil for anything else.
local combat_text = { on = false, size = 36, height = 0, font = "" }
COMMANDS["combatTextSP3"] = function(n, v, w)
    if v == "enable" or v == "disable" then
        combat_text.on = v == "enable"
        return combat_text.on, SCENE
    elseif v == "setFontSize" and n >= 2 and tonumber(w) then
        combat_text.size = math.floor(math.min(math.max(tonumber(w), 10), 100))
        return combat_text.size, SCENE
    elseif v == "setNameplateHeight" and n >= 2 and tonumber(w) then
        combat_text.height = math.min(math.max(tonumber(w), 0), 256)
        return combat_text.height, SCENE
    elseif v == "setFontName" and n >= 2 and (type(w) == "string" or type(w) == "number") then
        combat_text.font = tostring(w)
        return combat_text.font, SCENE
    elseif v == "debugText" then
        return "benilla: not drawn by the mod", SCENE
    end
    return nil
end
COMMANDS["addCombatText"] = function(n)
    if n < 5 then return STOCK end
    return SCENE
end

-- weatherAlwaysClear (weather.cpp): "enable"/"disable" clear all three kinds or none,
-- "enable<Kind>"/"disable<Kind>" let one through or clear it; anything else asks, three booleans,
-- whether rain, snow and sandstorm show. The core's weather reads the bits.
do
    local KIND = { Rain = 1, Snow = 2, Sandstorm = 4 }
    local cleared = 0
    COMMANDS["weatherAlwaysClear"] = function(_, v)
        if v == "enable" then cleared = 7
        elseif v == "disable" then cleared = 0
        elseif type(v) == "string" then
            local _, _, how, kind = string.find(v, "^(%a-)(Rain)$")
            if not how then _, _, how, kind = string.find(v, "^(%a-)(Snow)$") end
            if not how then _, _, how, kind = string.find(v, "^(%a-)(Sandstorm)$") end
            local bit = kind and KIND[kind]
            if bit and how == "disable" then
                if math.mod(math.floor(cleared / bit), 2) == 0 then cleared = cleared + bit end
                __unitxp_weather(cleared)
                return false
            elseif bit and how == "enable" then
                if math.mod(math.floor(cleared / bit), 2) == 1 then cleared = cleared - bit end
                __unitxp_weather(cleared)
                return true
            end
        end
        __unitxp_weather(cleared)
        if v == "enable" then return true end
        if v == "disable" then return false end
        local on = function(b) return math.mod(math.floor(cleared / b), 2) == 0 end
        return on(1), on(2), on(4)
    end
end

-- Camera numbers: ("set", number) stores within the bounds, anything else asks. cameraHeight and
-- cameraVerticalDisplacement are one number (the vertical addend) with their own bounds.
do
    local camera = { vertical = 0, horizontal = 0, pitch = 0 }
    local function number(key, lo, hi)
        return function(n, v, w)
            if v == "set" and n >= 2 and tonumber(w) then
                camera[key] = math.min(math.max(tonumber(w), lo), hi)
            end
            return camera[key]
        end
    end
    COMMANDS["cameraHeight"] = number("vertical", 0, 4)
    COMMANDS["cameraVerticalDisplacement"] = number("vertical", -1, 4)
    COMMANDS["cameraHorizontalDisplacement"] = number("horizontal", -4, 4)
    COMMANDS["cameraPitch"] = number("pitch", 0, 0.3)
end

-- onEvent: the four the mod's addon forwards answer true, anything else nil.
local ON_EVENT = { PLAYER_ENTERING_WORLD = true, PLAYER_LEAVING_WORLD = true,
    PLAYER_REGEN_ENABLED = true, PLAYER_REGEN_DISABLED = true }
COMMANDS["onEvent"] = function(_, e) return ON_EVENT[e] end

-- notify: the taskbar flash answers true, a system sound whether it played (none does here).
COMMANDS["notify"] = function(n, v)
    if v == "taskbarIcon" then return true end
    if v == "systemSound" and n >= 2 then return false end
    return nil
end

-- screenshot: "perfect" picks png (1), anything else jpg (0); the file type answered.
local screenshot_type = 0
COMMANDS["screenshot"] = function(_, v)
    screenshot_type = v == "perfect" and 1 or 0
    return screenshot_type
end

-- timer (cpptime.h): ("arm", after ms, period ms, "globalFunction") answers an id, counting up
-- from 1; the function is called with the id when due, each frame at most once, and again each
-- period (0: once, then the timer is gone). ("disarm", id) answers whether there was one,
-- ("size") how many there are.
do
    local timers, count, next_id, frame = {}, 0, 1, nil
    local function run()
        local now = GetTime()
        local due = {}
        for id, t in pairs(timers) do
            if now >= t.at then table.insert(due, id) end
        end
        table.sort(due)
        for _, id in ipairs(due) do
            local t = timers[id]
            if t then
                if t.period > 0 then
                    t.at = now + t.period
                else
                    timers[id] = nil
                    count = count - 1
                end
                local f = getglobal(t.handler)
                if type(f) == "function" then pcall(f, id) end
            end
        end
    end
    COMMANDS["timer"] = function(n, v, after, period, handler)
        if v == "arm" and n >= 4 and tonumber(after) and tonumber(period)
            and (type(handler) == "string" or type(handler) == "number") then
            if not frame then
                frame = CreateFrame("Frame")
                frame:SetScript("OnUpdate", run)
            end
            local id = next_id
            next_id = next_id + 1
            timers[id] = { at = GetTime() + math.max(0, tonumber(after)) / 1000,
                period = math.max(0, tonumber(period)) / 1000, handler = tostring(handler) }
            count = count + 1
            return id
        elseif v == "disarm" and n >= 2 and tonumber(after) then
            local id = tonumber(after)
            if timers[id] then
                timers[id] = nil
                count = count - 1
                return true
            end
            return false
        elseif v == "size" then
            return count
        end
        return nil
    end
end

-- A command's values, or the stock UnitXP(unit) where it hands the call on (nils kept: 5.0's
-- unpack honours `arg.n`).
local function answer(command, a, ...)
    if a == STOCK then
        if stock then return stock(command) end
        return 0
    end
    return a, unpack(arg)
end

-- The mod's gate: a command word and at least one more argument make a command; an unknown
-- command, or one argument, is the stock UnitXP(unit).
function UnitXP(command, ...)
    local f = type(command) == "string" and arg.n >= 1 and COMMANDS[command]
    if f then return answer(command, f(arg.n, unpack(arg))) end
    if stock then return stock(command) end
    return 0
end
