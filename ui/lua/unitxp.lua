-- UnitXP_SP3's UnitXP(command, ...) over the stock UnitXP(unit). A call whose first argument is
-- one of the mod's command words is the mod's; anything else is the stock experience getter.
-- The geometry comes from the app's per-frame board (ui/mod.rs).

local stock = UnitXP
local BUILD_STAMP = 1786777259 -- the "coffTimeDateStamp" this surface answers to

local settings = {
    farRange = 41, rangeCone = 2.2, inCombatFilter = true,
    FPScap = 0, backgroundFPScap = 0,
}
local switches = {}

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

local COMMANDS = {}

COMMANDS["nop"] = function() return true end
COMMANDS["version"] = function(what)
    if what == "coffTimeDateStamp" then return BUILD_STAMP end
    if what == "additionalInformation" then return "benilla native UnitXP_SP3" end
    return BUILD_STAMP
end
COMMANDS["distanceBetween"] = function(a, b, meter)
    if not (a and b) then return nil end
    return __unitxp_distance(a, b, meter)
end
COMMANDS["inSight"] = function(a, b)
    if not (a and b) then return nil end
    return __unitxp_insight(a, b)
end
COMMANDS["behind"] = function(a, b)
    if not (a and b) then return nil end
    return __unitxp_behind(a, b)
end
COMMANDS["unitPosition"] = function(u) return __unitxp_position(u or "player") end
COMMANDS["cameraPosition"] = function() return __unitxp_camera() end
COMMANDS["target"] = function(sub, arg) return target_mode(sub, arg) end
-- FPScap(n) / backgroundFPScap(n): the frame caps the app half applies, 0 for none; the mod
-- floors a set cap at 8 frames.
local function cap(v)
    v = tonumber(v)
    if not v then return nil end
    if v > 0 and v < 8 then v = 8 end
    return math.floor(v)
end
COMMANDS["FPScap"] = function(v)
    local n = cap(v)
    if n then settings.FPScap = n; __unitxp_fps(settings.FPScap, settings.backgroundFPScap) end
    return settings.FPScap
end
COMMANDS["backgroundFPScap"] = function(v)
    local n = cap(v)
    if n then settings.backgroundFPScap = n; __unitxp_fps(settings.FPScap, settings.backgroundFPScap) end
    return settings.backgroundFPScap
end
COMMANDS["notify"] = function() return true end
COMMANDS["timer"] = function() return nil end
-- The mod's on/off switches: "enable"/"disable" set one, anything else asks. Remembered only.
for _, name in ipairs({ "modernNameplateDistance", "hideEXPtext", "hideCritterNameplate",
    "prioritizeTargetNameplate", "prioritizeMarkedNameplate", "nameplateCombatFilter",
    "showInCombatNameplatesNearPlayer", "cameraFollowTarget", "cameraOrganicSmooth",
    "cameraPinHeight", "combatTextSP3" }) do
    local key = name -- 5.0 shares loop variables: copy for the closure
    COMMANDS[key] = function(v, w)
        if v == "debugText" then return "benilla: not drawn by the mod" end
        if v == "setFontSize" or v == "setFontName" or v == "setNameplateHeight" then
            switches[key .. v] = w
            return w
        end
        if v == "enable" or v == true or v == "disableRain" or v == "disableSnow" then
            switches[key] = true
        elseif v == "disable" or v == false or v == "enableRain" or v == "enableSnow" then
            switches[key] = false
        end
        -- the second value: whether the mod's own drawing is up (no debug text wanted)
        return switches[key] or false, true
    end
end
-- weatherAlwaysClear (weather.cpp): "enable"/"disable" clear all three kinds or none,
-- "enable<Kind>"/"disable<Kind>" let one through or clear it; anything else asks, three booleans,
-- whether rain, snow and sandstorm show. The core's weather reads the bits.
do
    local KIND = { Rain = 1, Snow = 2, Sandstorm = 4 }
    local cleared = 0
    COMMANDS["weatherAlwaysClear"] = function(v)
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

-- Camera numbers: ("set", value) stores, anything else asks.
for _, name in ipairs({ "cameraVerticalDisplacement", "cameraHeight", "cameraPitch",
    "cameraHorizontalDisplacement" }) do
    local key = name
    COMMANDS[key] = function(v, w)
        if v == "set" and tonumber(w) then settings[key] = tonumber(w) end
        return settings[key] or 0
    end
end
COMMANDS["addCombatText"] = function() return true end
COMMANDS["screenshot"] = function() return true end
COMMANDS["onEvent"] = function() return nil end

-- The mod's gate: two or more arguments make a command; an unknown command, or one argument,
-- is the stock UnitXP(unit).
function UnitXP(command, a, b, c, d)
    if a ~= nil and type(command) == "string" then
        local f = COMMANDS[command]
        if f then return f(a, b, c, d) end
    end
    if stock then return stock(command) end
    return 0
end
