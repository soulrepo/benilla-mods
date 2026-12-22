-- ClassicAPI's combat log engine, Lua half: the entries the app half raises as
-- CLASSICAPI_COMBAT_LOG_RAW(subevent, srcGuid, dstGuid, suffix...), named and flagged here, kept
-- (2000 at most), and fired as COMBAT_LOG_EVENT_UNFILTERED and, through the filters,
-- COMBAT_LOG_EVENT. CombatLogGetCurrentEventInfo, the filter calls and the entry cursor read them.

-- combatLogRetentionTime (combatlog/History.cpp): a new entry lets go of the oldest once that one
-- is that many seconds old.
__classicapi_register_cvar("combatLogRetentionTime", "300")
local function retention()
    local v = tonumber(GetCVar("combatLogRetentionTime")) or 300
    if v < 0 then v = 0 end
    return math.min(v, 2147483)
end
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
-- Counts the files opened, so an encounter's end line goes only where its start did.
local clog_session = 0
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
        clog_session = clog_session + 1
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
    if string.find(sub, "^SPELL_") or string.find(sub, "^RANGE_") or string.find(sub, "^DAMAGE_S") then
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

-- ── Death recap (combatlog/DeathRecap.cpp) ─────────────────────────────────────────────────
-- 3.80.2's, built from the log when the player dies: the entries on the player newest first,
-- back to the previous death, keeping at most 5 damage hits with damage past the overkill and
-- every SPELL_INSTAKILL; a hit with overkill starts the list over, so the killing blow is first.
-- Each death takes the next ID, -1 when nothing was kept; 15 recaps are kept. The player's
-- UNIT_DIED carries the ID (arg12), any other unit's -1. 1.12 logs no overkill, so it is the
-- damage past the player's health as the hit was logged (currentHP), as upstream predicts it.
local RECAPS, RECAP_EVENTS = 15, 5
local recaps, lastRecap, recapSlot, lastPlayerDeath = {}, 0, 0, nil
local DAMAGE_AT = { SWING_DAMAGE = 12, ENVIRONMENTAL_DAMAGE = 13, RANGE_DAMAGE = 15, SPELL_DAMAGE = 15,
    SPELL_PERIODIC_DAMAGE = 15, DAMAGE_SHIELD = 15, DAMAGE_SPLIT = 15 }
-- A drain's "amount" in 3.80.2's walk is its power type (the field the damage amount sits in).
local DRAIN_AT = { SPELL_DRAIN = 16, SPELL_LEECH = 16, SPELL_PERIODIC_DRAIN = 16, SPELL_PERIODIC_LEECH = 16 }
local SPELL_PREFIXED = { RANGE_DAMAGE = true, SPELL_DAMAGE = true, SPELL_PERIODIC_DAMAGE = true,
    DAMAGE_SHIELD = true, DAMAGE_SPLIT = true, SPELL_INSTAKILL = true, SPELL_DRAIN = true,
    SPELL_LEECH = true, SPELL_PERIODIC_DRAIN = true, SPELL_PERIODIC_LEECH = true }
local function amount_of(e)
    local at = DAMAGE_AT[e[2]] or DRAIN_AT[e[2]]
    return at and tonumber(e[at]) or 0
end
local function overkill_of(e)
    if not DAMAGE_AT[e[2]] then return 0 end
    local a = amount_of(e)
    local hp = e.currentHP
    if not hp then return 0 end
    return (a > hp) and (a - hp) or 0
end
local function is_death(sub) return sub == "UNIT_DIED" or sub == "UNIT_DESTROYED" or sub == "UNIT_DISSIPATES" end
local function recap_table(e)
    local t = { timestamp = e[1], event = e[2], hideCaster = e[3] and true or false,
        sourceGUID = e[4], sourceName = e[5], sourceFlags = e[6], sourceRaidFlags = e[7],
        destGUID = e[8], destName = e[9], destFlags = e[10], destRaidFlags = e[11],
        currentHP = e.currentHP or 0 }
    local at = 12
    if SPELL_PREFIXED[e[2]] then
        t.spellId, t.spellName, t.spellSchool = e[12], e[13], e[14]
        at = 15
    elseif e[2] == "ENVIRONMENTAL_DAMAGE" then
        t.environmentalType = e[12]
        at = 13
    end
    if DAMAGE_AT[e[2]] then
        t.amount = e[at]
        t.overkill = overkill_of(e)
        t.school, t.resisted, t.blocked, t.absorbed = e[at + 2], e[at + 3], e[at + 4], e[at + 5]
        t.critical, t.glancing, t.crushing = e[at + 6] and true or false, e[at + 7] and true or false,
            e[at + 8] and true or false
        t.isOffHand = false
    elseif DRAIN_AT[e[2]] then
        t.amount, t.powerType, t.extraAmount = e[at], e[at + 1], e[at + 2]
    end
    return t
end
local function on_player_died(guid)
    local kept, count = {}, 0
    for i = last, first, -1 do
        local e = entries[i]
        if e and e[8] == guid then
            if is_death(e[2]) then break end
            local keep = e[2] == "SPELL_INSTAKILL"
            if DAMAGE_AT[e[2]] or DRAIN_AT[e[2]] then
                local ok = overkill_of(e)
                local net = (ok < 1) and amount_of(e) or (amount_of(e) - ok)
                if net >= 1 then
                    if ok > 0 then count = 0 end
                    keep = true
                end
            end
            if keep then
                count = count + 1
                kept[count] = e
            end
            if count >= RECAP_EVENTS then break end
        end
    end
    lastRecap = lastRecap + 1
    if count == 0 then return -1 end
    recapSlot = math.mod(recapSlot, RECAPS) + 1
    local events = {}
    for i = 1, count do events[i] = kept[i] end
    recaps[recapSlot] = { id = lastRecap, maxHealth = UnitHealthMax("player") or 0, events = events }
    return lastRecap
end
local function find_recap(id)
    if id == nil then id = lastRecap end
    id = tonumber(id)
    if not id or id <= 0 then return nil end
    for _, r in pairs(recaps) do
        if r.id == id then return r end
    end
end
C_DeathRecap = C_DeathRecap or {}
function C_DeathRecap.GetRecapEvents(id)
    local r = find_recap(id)
    if not r then return nil end
    local out = {}
    for i, e in ipairs(r.events) do out[i] = recap_table(e) end
    return out
end
function C_DeathRecap.GetRecapLink(id)
    local r = find_recap(id)
    if not r then return DEATH_RECAP_TEXT or "" end
    return string.format(DEATH_RECAP_LINK or "", r.id)
end
function C_DeathRecap.GetRecapMaxHealth(id)
    local r = find_recap(id)
    return r and r.maxHealth or 0
end
function C_DeathRecap.HasRecapEvents(id) return find_recap(id) ~= nil end

-- ── Encounters and the boss list (combatlog/Encounter.cpp, BossCreatures.cpp, unit/Boss.cpp) ──
-- 1.12 has no encounter table, so a boss is a world boss (rank 3) or a creature an addon listed.
-- The first entry between a hostile boss and a unit of the group starts the encounter; later
-- bosses the group fights join it. It ends in a kill when every engaged boss is dead, friendly or
-- (once one died) gone from view; in a wipe when the group was seen fighting and no member in
-- view is in combat any more; and in a wipe at a loading screen. Its bosses, in the order they
-- joined, are boss1 to boss5 until the end, and each change fires INSTANCE_ENCOUNTER_ENGAGE_UNIT.
local listed = {}               -- creature ID -> true, for this Lua state
local encounter_observe
local enc                       -- the encounter: { id, name, difficulty, size, session, bosses, fought }
local function creature_id(guid)
    if not guid or string.sub(guid, 3, 6) ~= "F130" then return nil end
    return tonumber(string.sub(guid, 7, 12), 16)
end
local function is_boss(guid)
    local id = creature_id(guid)
    if not id then return false end
    return listed[id] or UnitClassification(guid) == "worldboss"
end
local function group_size()
    local raid = GetNumRaidMembers and GetNumRaidMembers() or 0
    if raid > 0 then return raid end
    return (GetNumPartyMembers and GetNumPartyMembers() or 0) + 1
end
local function difficulty(size)
    local inInstance, kind = IsInInstance()
    if not inInstance then return 0 end
    if kind == "raid" then return size > 20 and 9 or 148 end
    if kind == "party" then return 1 end
    return 0
end
local function fields()
    return "," .. enc.id .. ',"' .. enc.name .. '",' .. enc.difficulty .. "," .. enc.size
end
local function boss_changed()
    __classicapi_set_bosses(enc and enc.bosses[1] and enc.bosses[1].guid, enc and enc.bosses[2] and enc.bosses[2].guid,
        enc and enc.bosses[3] and enc.bosses[3].guid, enc and enc.bosses[4] and enc.bosses[4].guid,
        enc and enc.bosses[5] and enc.bosses[5].guid)
    __classicapi_fire("INSTANCE_ENCOUNTER_ENGAGE_UNIT")
end
local function friendly(guid) return UnitReaction(guid, "player") and UnitReaction(guid, "player") >= 4 end
local function beaten(gone_counts)
    for _, b in ipairs(enc.bosses) do
        if not b.dead then
            if UnitExists(b.guid) then
                if not friendly(b.guid) then return false end
            elseif not gone_counts then
                return false
            end
        end
    end
    return true
end
local function encounter_end(success)
    if enc.session ~= 0 and logging_was and clog_session == enc.session then
        __classicapi_clog_line("ENCOUNTER_END" .. fields() .. (success and ",1" or ",0"))
    end
    enc = nil
    boss_changed()
end
local function engaged(guid)
    for _, b in ipairs(enc.bosses) do
        if b.guid == guid then return b end
    end
end
local function engage(guid, flags, name)
    if bit.band(flags or 0, 0x40) == 0 or not is_boss(guid) then return end
    if UnitExists(guid) and UnitIsDead(guid) then return end
    if not enc then
        local size = group_size()
        enc = { id = creature_id(guid), name = name or UNKNOWNOBJECT or "", size = size,
            difficulty = difficulty(size), bosses = { { guid = guid } }, fought = false,
            session = (file_on() and clog_session) or 0 }
        if enc.session ~= 0 then
            __classicapi_clog_line("ENCOUNTER_START" .. fields() .. "," .. (__classicapi_map_id() or 0) .. ",2")
        end
        boss_changed()
    elseif not engaged(guid) then
        table.insert(enc.bosses, { guid = guid })
        boss_changed()
    end
end
-- COMBATLOG_OBJECT_AFFILIATION_MINE, _PARTY and _RAID.
local GROUP = 0x7
encounter_observe = function(e)
    local sub, src, dst = e[2], e[4], e[8]
    if sub == "UNIT_DIED" or sub == "UNIT_DESTROYED" then
        local b = enc and engaged(dst)
        if b then
            b.dead = true
            if beaten(true) then encounter_end(true) end
        end
        return
    end
    if sub == "PARTY_KILL" or sub == "SPELL_AURA_REMOVED" or sub == "SPELL_AURA_REMOVED_DOSE" then return end
    if src and src ~= "0x0000000000000000" and bit.band(e[10] or 0, GROUP) ~= 0 then engage(src, e[6], e[5]) end
    if dst and dst ~= "0x0000000000000000" and bit.band(e[6] or 0, GROUP) ~= 0 then engage(dst, e[10], e[9]) end
end
local function group_fighting()
    if UnitAffectingCombat("player") then return true end
    for i = 1, (GetNumRaidMembers and GetNumRaidMembers() or 0) do
        if UnitAffectingCombat("raid" .. i) then return true end
    end
    for i = 1, 4 do
        if UnitExists("party" .. i) and UnitAffectingCombat("party" .. i) then return true end
    end
    return false
end
local encounterWatch = CreateFrame("Frame")
encounterWatch:SetScript("OnUpdate", function()
    if not enc then return end
    if beaten(false) then return encounter_end(true) end
    if group_fighting() then
        enc.fought = true
    elseif enc.fought then
        encounter_end(false)
    end
end)
encounterWatch:RegisterEvent("PLAYER_ENTERING_WORLD")
encounterWatch:SetScript("OnEvent", function() if enc then encounter_end(false) end end)

-- C_InstanceEncounter.AddBossCreatureID / RemoveBossCreatureID (creatureID or creatureIDs): a
-- bad entry raises before any is applied. GetBossCreatureIDs() -> the IDs, ascending.
C_InstanceEncounter = C_InstanceEncounter or {}
local function each_id(v, usage, apply)
    local function id_of(x)
        local n = tonumber(x)
        if n and n >= 0 and n <= 4294967295 and n == math.floor(n) then return n end
    end
    if type(v) ~= "table" then
        local n = id_of(v)
        if not n then error(usage, 3) end
        return apply(n)
    end
    local ids, i = {}, 1
    while v[i] ~= nil do
        ids[i] = id_of(v[i])
        if not ids[i] then error(usage .. " - Current Field: [" .. i .. "]", 3) end
        i = i + 1
    end
    for _, n in ipairs(ids) do apply(n) end
end
function C_InstanceEncounter.AddBossCreatureID(v)
    each_id(v, "Usage: C_InstanceEncounter.AddBossCreatureID(creatureID or creatureIDs)", function(n) listed[n] = true end)
end
function C_InstanceEncounter.RemoveBossCreatureID(v)
    each_id(v, "Usage: C_InstanceEncounter.RemoveBossCreatureID(creatureID or creatureIDs)", function(n) listed[n] = nil end)
end
function C_InstanceEncounter.GetBossCreatureIDs()
    local out = {}
    for id in pairs(listed) do table.insert(out, id) end
    table.sort(out)
    return out
end

function CombatLogGetRetentionTime() return tonumber(GetCVar("combatLogRetentionTime")) or 300 end
function CombatLogSetRetentionTime(seconds)
    if type(seconds) ~= "number" and not (type(seconds) == "string" and tonumber(seconds)) then
        error("Usage: CombatLogSetRetentionTime(seconds)", 2)
    end
    SetCVar("combatLogRetentionTime", tostring(math.floor(tonumber(seconds))))
end

-- One raw entry: named, flagged, kept and fired. `a` holds the suffix, arg4 to arg16.
local function log_raw(sub, sg, dg, a)
    local sf, sn, srf = flags_of(sg)
    local df, dn, drf = flags_of(dg)
    local e = { GetTime(), sub, false, sg, sn, sf, srf or 0, dg, dn, df, drf or 0,
        a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13] }
    e.n = 23
    local me = UnitGUID and UnitGUID("player")
    if dg and dg == me and (DAMAGE_AT[sub] or DRAIN_AT[sub] or sub == "SPELL_INSTAKILL") then
        e.currentHP = UnitHealth("player")
    end
    if sub == "UNIT_DIED" then
        if dg and dg == me then
            -- One death, one ID: PLAYER_DEAD may have logged it already.
            if lastPlayerDeath and GetTime() - lastPlayerDeath < 2 then return end
            lastPlayerDeath = GetTime()
            e[12] = on_player_died(dg)
        else
            e[12] = -1
        end
    end
    if count() > 0 and entries[first] and e[1] - entries[first][1] >= retention() then
        entries[first] = nil
        first = first + 1
    end
    last = last + 1
    entries[last] = e
    current = e
    swing_of(e)
    encounter_observe(e)
    write_line(e)
    __classicapi_fire("COMBAT_LOG_EVENT_UNFILTERED", unpack(e, 1, e.n))
    if passes(e) then
        __classicapi_fire("COMBAT_LOG_EVENT", unpack(e, 1, e.n))
    end
    current = nil
end

local listener = CreateFrame("Frame")
listener:RegisterEvent("CLASSICAPI_COMBAT_LOG_RAW")
listener:SetScript("OnEvent", function()
    if event ~= "CLASSICAPI_COMBAT_LOG_RAW" then return end
    log_raw(arg1, arg2, arg3, { arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13, arg14, arg15, arg16 })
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

-- The player's own death: 1.12 logs no UNIT_DIED for it unless a player killed (PARTYKILLLOG), so
-- the death raises one through the log, as upstream's death watch does.
do
    local f = CreateFrame("Frame")
    f:RegisterEvent("PLAYER_DEAD")
    f:RegisterEvent("PLAYER_ENTERING_WORLD")
    f:SetScript("OnEvent", function()
        if event == "PLAYER_ENTERING_WORLD" then return end
        local me = UnitGUID and UnitGUID("player")
        if not me or (lastPlayerDeath and GetTime() - lastPlayerDeath < 2) then return end
        log_raw("UNIT_DIED", "0x0000000000000000", me, {})
    end)
end
