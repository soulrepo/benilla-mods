-- ClassicAPI's combat log engine, Lua half: the entries the app half raises as
-- CLASSICAPI_COMBAT_LOG_RAW(subevent, srcGuid, dstGuid, suffix...), named and flagged here, kept
-- (2000 at most), and fired as COMBAT_LOG_EVENT_UNFILTERED and, through the filters,
-- COMBAT_LOG_EVENT. CombatLogGetCurrentEventInfo, the filter calls and the entry cursor read them.

local MAX = 2000
local entries, first, last = {}, 1, 0   -- entries[first .. last]
local current                     -- the entry being dispatched
local filters = {}                -- { events = set|nil, src = mask, dst = mask }
local cursor = 0                  -- index into the filtered view

local B = bit.bor
local function flags_of(guid)
    if not guid or guid == "0x0000000000000000" then return 0, nil end
    if not UnitExists(guid) then
        return COMBATLOG_OBJECT_NONE or 0x80000000, nil
    end
    local f = 0
    local isPlayer = UnitIsPlayer(guid)
    if UnitIsUnit(guid, "player") or (UnitExists("pet") and UnitIsUnit(guid, "pet")) then
        f = B(f, COMBATLOG_OBJECT_AFFILIATION_MINE)
    elseif UnitInParty and UnitInParty(guid) then
        f = B(f, COMBATLOG_OBJECT_AFFILIATION_PARTY)
    elseif UnitInRaid and UnitInRaid(guid) then
        f = B(f, COMBATLOG_OBJECT_AFFILIATION_RAID)
    else
        f = B(f, COMBATLOG_OBJECT_AFFILIATION_OUTSIDER)
    end
    if UnitCanAttack("player", guid) then
        f = B(f, COMBATLOG_OBJECT_REACTION_HOSTILE)
    elseif UnitIsFriend("player", guid) then
        f = B(f, COMBATLOG_OBJECT_REACTION_FRIENDLY)
    else
        f = B(f, COMBATLOG_OBJECT_REACTION_NEUTRAL)
    end
    if isPlayer or UnitPlayerControlled(guid) then
        f = B(f, COMBATLOG_OBJECT_CONTROL_PLAYER)
    else
        f = B(f, COMBATLOG_OBJECT_CONTROL_NPC)
    end
    if isPlayer then
        f = B(f, COMBATLOG_OBJECT_TYPE_PLAYER)
    elseif UnitPlayerControlled(guid) then
        f = B(f, COMBATLOG_OBJECT_TYPE_PET)
    else
        f = B(f, COMBATLOG_OBJECT_TYPE_NPC)
    end
    if UnitExists("target") and UnitIsUnit(guid, "target") then f = B(f, COMBATLOG_OBJECT_TARGET) end
    local raidFlags = 0
    local mark = GetRaidTargetIndex(guid)
    if mark then raidFlags = 2 ^ (mark - 1) end
    return f, UnitName(guid), raidFlags
end

local function passes(e)
    if table.getn(filters) == 0 then return true end
    for _, flt in ipairs(filters) do
        if (not flt.events or flt.events[e[2]])
            and (not flt.src or flt.src == 0 or bit.band(flt.src, e[6] or 0) ~= 0)
            and (not flt.dst or flt.dst == 0 or bit.band(flt.dst, e[10] or 0) ~= 0) then
            return true
        end
    end
    return false
end

local function count() return last - first + 1 end

-- PLAYER_SWING(seconds, swingType): the player's swing landed (or missed), so the next is a
-- full weapon speed away. Ranged swings are Auto Shot and Shoot casts.
local RANGED_SWINGS = { [75] = true, [5019] = true, [2764] = true, [3018] = true }
local player_guid
local function swing_of(e)
    player_guid = player_guid or UnitGUID("player")
    if not player_guid or e[4] ~= player_guid then return end
    local kind
    if e[2] == "SWING_DAMAGE" then
        kind = e[21] and 1 or 0
    elseif e[2] == "SWING_MISSED" then
        kind = e[13] and 1 or 0
    elseif e[2] == "SPELL_CAST_SUCCESS" and RANGED_SWINGS[e[12]] then
        kind = 2
    else
        return
    end
    local speed
    if kind == 2 then
        speed = UnitRangedDamage("player")
    else
        local mh, oh = UnitAttackSpeed("player")
        speed = kind == 1 and oh or mh
    end
    if speed and speed > 0 then __classicapi_fire("PLAYER_SWING", speed, kind) end
end

-- ── the combat log file (classicCombatLogging): Classic Era lines, COMBAT_LOG_VERSION 9 ──
local realm
local function era_guid(guid)
    if not guid or guid == "0x0000000000000000" then return "0000000000000000" end
    local hi = string.sub(guid, 3, 6)
    if hi == "0000" then
        return "Player-0-" .. string.sub(guid, 11, 18)
    end
    local entry = tonumber(string.sub(guid, 7, 12), 16) or 0
    local kind = (hi == "F140") and "Pet" or ((hi == "F110") and "GameObject" or "Creature")
    return kind .. "-0-0-0-0-" .. entry .. "-00" .. string.sub(guid, 11, 18)
end
local function era_name(guid, name)
    if not name then return "nil" end
    realm = realm or (GetRealmName and GetRealmName()) or ""
    if guid and string.sub(guid, 3, 6) == "0000" and realm ~= "" then
        name = name .. "-" .. realm
    end
    return '"' .. name .. '"'
end
local function era_value(v)
    local t = type(v)
    if t == "nil" or v == false then return "nil" end
    if v == true then return "1" end
    if t == "number" then
        if v == math.floor(v) then return string.format("%d", v) end
        return tostring(v)
    end
    return tostring(v)
end
local logging_was = false
local function log_header()
    __classicapi_clog_line("COMBAT_LOG_VERSION,9,ADVANCED_LOG_ENABLED," ..
        (GetCVar("advancedCombatLogging") == "1" and "1" or "0") .. ",BUILD_VERSION,1.15.5,PROJECT_ID,2")
    local zone = GetRealZoneText and GetRealZoneText() or ""
    __classicapi_clog_line('ZONE_CHANGE,0,"' .. zone .. '",0')
end
local function file_on()
    local on = LoggingCombat and LoggingCombat() and GetCVar("classicCombatLogging") ~= "0"
    on = on and true or false
    if on and not logging_was then
        __classicapi_clog_start()
        log_header()
    end
    logging_was = on
    return on
end
local function write_line(e)
    if not file_on() then return end
    local parts = { e[2], era_guid(e[4]), era_name(e[4], e[5]), string.format("0x%x", e[6] or 0),
        string.format("0x%x", e[7] or 0), era_guid(e[8]), era_name(e[8], e[9]),
        string.format("0x%x", e[10] or 0), string.format("0x%x", e[11] or 0) }
    local i = 12
    local sub = e[2] or ""
    if string.find(sub, "^SPELL_") or string.find(sub, "^RANGE_") then
        table.insert(parts, era_value(e[12]))
        table.insert(parts, '"' .. tostring(e[13] or "") .. '"')
        table.insert(parts, string.format("0x%x", tonumber(e[14]) or 0))
        i = 15
    end
    for k = i, e.n do table.insert(parts, era_value(e[k])) end
    -- trailing nils trimmed
    while table.getn(parts) > 9 and parts[table.getn(parts)] == "nil" do table.remove(parts) end
    __classicapi_clog_line(table.concat(parts, ","))
end

local zoneWatch = CreateFrame("Frame")
zoneWatch:RegisterEvent("ZONE_CHANGED_NEW_AREA")
zoneWatch:RegisterEvent("PLAYER_ENTERING_WORLD")
zoneWatch:SetScript("OnEvent", function()
    if file_on() then log_header() end
end)

local listener = CreateFrame("Frame")
listener:RegisterEvent("CLASSICAPI_COMBAT_LOG_RAW")
listener:SetScript("OnEvent", function()
    if event ~= "CLASSICAPI_COMBAT_LOG_RAW" then return end
    local sub, sg, dg = arg1, arg2, arg3
    local sf, sn, srf = flags_of(sg)
    local df, dn, drf = flags_of(dg)
    local e = { GetTime(), sub, false, sg, sn, sf, srf or 0, dg, dn, df, drf or 0,
        arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13, arg14, arg15, arg16 }
    e.n = 23
    last = last + 1
    entries[last] = e
    if count() > MAX then entries[first] = nil; first = first + 1 end
    current = e
    swing_of(e)
    write_line(e)
    __classicapi_fire("COMBAT_LOG_EVENT_UNFILTERED", unpack(e, 1, e.n))
    if passes(e) then
        __classicapi_fire("COMBAT_LOG_EVENT", unpack(e, 1, e.n))
    end
    current = nil
end)

function CombatLogGetCurrentEventInfo()
    local e = current or entries[first + cursor - 1]
    if not e then return nil end
    return unpack(e, 1, e.n)
end

function CombatLogResetFilter() filters = {} end
function CombatLogAddFilter(eventList, srcMask, dstMask)
    local set
    if type(eventList) == "string" and eventList ~= "" then
        set = {}
        for name in string.gfind(eventList, "[^,%s]+") do set[name] = true end
    end
    table.insert(filters, { events = set, src = srcMask, dst = dstMask })
end

-- The filtered view as a list of entries, oldest first.
local function view()
    local out = {}
    for i = first, last do
        local e = entries[i]
        if e and passes(e) then table.insert(out, e) end
    end
    return out
end

function CombatLogGetNumEntries(ignoreFilter)
    if ignoreFilter then return count() end
    return table.getn(view())
end
function CombatLogSetCurrentEntry(i, ignoreFilter)
    local n = CombatLogGetNumEntries(ignoreFilter)
    if i < 0 then i = n + i + 1 end
    cursor = i
    return cursor >= 1 and cursor <= n
end
function CombatLogGetCurrentEntry(ignoreFilter)
    local list = ignoreFilter and nil or view()
    local e = list and list[cursor] or entries[first + cursor - 1]
    if not e then return nil end
    return unpack(e, 1, e.n)
end
function CombatLogAdvanceEntry(step, ignoreFilter)
    cursor = cursor + (step or 1)
    local n = CombatLogGetNumEntries(ignoreFilter)
    return cursor >= 1 and cursor <= n
end
function CombatLogClearEntries() entries, first, last, cursor = {}, 1, 0, 0 end
function CombatLog_Object_IsA(flags, mask)
    if not flags or not mask then return false end
    return bit.band(flags, mask) ~= 0
end
