-- C_DamageMeter (ClassicAPI's src/damagemeter, docs/API.md "DamageMeter"), counted in Lua off
-- COMBAT_LOG_EVENT_UNFILTERED (combatlog.lua). Sessions are fights: one opens when the group
-- goes into combat or first trades a hit with an enemy, and closes when nobody in the group is
-- in combat. The last 30 are kept; older ones fold into Expired. Overall is every session since
-- the reset. Nothing is counted while damageMeterEnabled is off.
--
-- Differences from the DLL: no boss-encounter sessions, Interrupts and Dispels stay empty (1.12's
-- log has neither), healing counts overhealing, and only deaths the server logs (a group
-- member's, or a kill by the group) are seen.

local D = C_DamageMeter or {}
C_DamageMeter = D

local T = Enum.DamageMeterType
local MAX_SESSIONS = 30
local SWING = 6603

local sessions = {}      -- kept sessions, oldest first
local overall, expired   -- accumulators
local open               -- the open session, also sessions[n]
local nextID = 1
local dirty = {}         -- [type] = { [sessionID] = true }
local newSession, wasReset = false, false

local function enabled() return GetCVar("damageMeterEnabled") == "1" end

local function new_session(id, name)
    return { sessionID = id, name = name or "", started = GetTime(), duration = 0,
        data = {}, closed = false }
end

-- ── who is who ────────────────────────────────────────────────────────────────────────────
local B = bit.band
local AFFIL_GROUP = 0x7      -- mine, party, raid
local HOSTILE_OR_NEUTRAL = 0x60

local owners = {}            -- pet guid -> owner guid, rebuilt now and then
local function rebuild_owners()
    owners = {}
    local function pair(pet, owner)
        local p, o = UnitGUID(pet), UnitGUID(owner)
        if p and o then owners[p] = o end
    end
    pair("pet", "player")
    for i = 1, 4 do pair("partypet" .. i, "party" .. i) end
    local n = GetNumRaidMembers and GetNumRaidMembers() or 0
    for i = 1, n do pair("raidpet" .. i, "raid" .. i) end
end

local function creature_id(guid)
    if not guid or string.len(guid) < 18 then return nil end
    -- 1.12 creature guids: 0xF130 + entry (6 hex) + counter.
    local hi = string.sub(guid, 3, 6)
    if hi ~= "F130" and hi ~= "F140" and hi ~= "F150" then return nil end
    return tonumber(string.sub(guid, 7, 12), 16)
end

local function is_player_guid(guid)
    return guid and string.sub(guid, 3, 6) == "0000"
end

local function class_of(guid)
    if not guid or not UnitExists(guid) or not UnitIsPlayer(guid) then return "" end
    local _, c = UnitClass(guid)
    return c or ""
end

-- The source key and its fields for a unit.
local function source_of(guid, name, flags, display)
    local cid = (not is_player_guid(guid) and not owners[guid] and B(flags or 0, 0x1000) == 0)
        and creature_id(guid) or nil
    local key = cid and ("c" .. cid) or (guid or "?")
    return key, {
        sourceGUID = not cid and guid or nil,
        sourceCreatureID = cid,
        name = name or UNKNOWN or "",
        classFilename = class_of(guid),
        classification = (guid and UnitExists(guid) and UnitClassification and UnitClassification(guid)) or "normal",
        totalAmount = 0,
        amountPerSecond = 0,
        isLocalPlayer = guid ~= nil and guid == UnitGUID("player"),
        deathTimeSeconds = 0,
        sourceDisplayType = display,
        factionGroup = (guid and UnitExists(guid) and UnitIsPlayer(guid)) and (UnitFactionGroup(guid)) or nil,
        deathRecapID = 0,
        specIconID = 0,
        spells = {},
        deaths = 0,
    }
end

-- ── counting ─────────────────────────────────────────────────────────────────────────────
local function add(session, dtype, key, proto, spellID, amount, creatureName, unitName)
    local data = session.data[dtype]
    if not data then data = {}; session.data[dtype] = data end
    local src = data[key]
    if not src then
        src = {}
        for k, v in pairs(proto) do src[k] = v end
        src.spells = {}
        data[key] = src
    end
    src.totalAmount = src.totalAmount + amount
    local skey = spellID .. "\001" .. (unitName or "")
    local sp = src.spells[skey]
    if not sp then
        sp = { spellID = spellID, totalAmount = 0, creatureName = creatureName or "", overkillAmount = 0,
            unitName = unitName or "" }
        src.spells[skey] = sp
    end
    sp.totalAmount = sp.totalAmount + amount
    dirty[dtype] = dirty[dtype] or {}
    dirty[dtype][session.sessionID] = true
end

local function record(dtype, key, proto, spellID, amount, creatureName, unitName)
    if not open then return end
    add(open, dtype, key, proto, spellID, amount, creatureName, unitName)
    add(overall, dtype, key, proto, spellID, amount, creatureName, unitName)
end

local function start_session()
    if open and not open.closed then return end
    if open then open.duration = open.stop - open.started end
    open = new_session(nextID)
    nextID = nextID + 1
    table.insert(sessions, open)
    if table.getn(sessions) > MAX_SESSIONS then
        local old = table.remove(sessions, 1)
        for dtype, data in pairs(old.data) do
            for key, src in pairs(data) do
                for _, sp in pairs(src.spells) do
                    add(expired, dtype, key, src, sp.spellID, sp.totalAmount, sp.creatureName, sp.unitName)
                end
            end
        end
        expired.duration = expired.duration + old.duration
    end
    newSession = true
end

local function group_in_combat()
    if UnitAffectingCombat("player") then return true end
    if UnitExists("pet") and UnitAffectingCombat("pet") then return true end
    for i = 1, 4 do
        if UnitExists("party" .. i) and UnitAffectingCombat("party" .. i) then return true end
    end
    local n = GetNumRaidMembers and GetNumRaidMembers() or 0
    for i = 1, n do
        if UnitAffectingCombat("raid" .. i) then return true end
    end
    return false
end

local DAMAGE = { SWING_DAMAGE = true, SPELL_DAMAGE = true, SPELL_PERIODIC_DAMAGE = true,
    RANGE_DAMAGE = true, ENVIRONMENTAL_DAMAGE = true }
local HEAL = { SPELL_HEAL = true, SPELL_PERIODIC_HEAL = true }

local function on_entry()
    local _, sub, _, sg, sn, sf, _, dg, dn, df, _, a12, a13, a14, a15 = CombatLogGetCurrentEventInfo()
    if not sub then return end
    sf, df = sf or 0, df or 0
    local srcAlly = B(sf, AFFIL_GROUP) ~= 0
    local dstAlly = B(df, AFFIL_GROUP) ~= 0
    local dstEnemy = not dstAlly and B(df, HOSTILE_OR_NEUTRAL) ~= 0
    local srcEnemy = not srcAlly and B(sf, HOSTILE_OR_NEUTRAL) ~= 0

    if DAMAGE[sub] then
        local spellID, amount
        if sub == "SWING_DAMAGE" then spellID, amount = SWING, a12
        elseif sub == "ENVIRONMENTAL_DAMAGE" then spellID, amount = 0, a13
        else spellID, amount = a12, a15 end
        amount = tonumber(amount) or 0
        if amount <= 0 then return end
        if (srcAlly and dstEnemy) or (srcEnemy and dstAlly) then
            start_session()
            if open and open.name == "" then
                open.name = (srcAlly and dn or sn) or ""
            end
        end
        if not open then return end
        if srcAlly and dstEnemy then
            local owner = owners[sg]
            local who = owner or sg
            local whoName = owner and UnitName(owner) or sn
            local key, proto = source_of(who, whoName, owner and 0 or sf, Enum.DamageMeterSourceDisplayType.Ally)
            local petName = owner and sn or ""
            record(T.DamageDone, key, proto, spellID, amount, petName)
            record(T.Dps, key, proto, spellID, amount, petName)
            local ekey, eproto = source_of(dg, dn, df, Enum.DamageMeterSourceDisplayType.Enemy)
            record(T.EnemyDamageTaken, ekey, eproto, spellID, amount, nil, sn)
        end
        if dstAlly then
            local key, proto = source_of(dg, dn, df, Enum.DamageMeterSourceDisplayType.Ally)
            record(T.DamageTaken, key, proto, spellID, amount, nil, sn or "")
            if open then open.lastHit = open.lastHit or {}; open.lastHit[dg] = { spellID, amount, sn or "" } end
        end
    elseif HEAL[sub] then
        if not srcAlly or not open then return end
        local amount = tonumber(a15) or 0
        if amount <= 0 then return end
        local owner = owners[sg]
        local who = owner or sg
        local key, proto = source_of(who, owner and UnitName(owner) or sn, owner and 0 or sf,
            Enum.DamageMeterSourceDisplayType.Ally)
        record(T.HealingDone, key, proto, a12, amount, owner and sn or "")
        record(T.Hps, key, proto, a12, amount, owner and sn or "")
    elseif sub == "UNIT_DIED" then
        if not dstAlly or not open then return end
        local key, proto = source_of(dg, dn, df, Enum.DamageMeterSourceDisplayType.Ally)
        local hit = open.lastHit and open.lastHit[dg] or { 0, 0, "" }
        record(T.Deaths, key, proto, hit[1], 1, nil, hit[3])
        local data = open.data[T.Deaths]
        if data and data[key] then data[key].deathTimeSeconds = GetTime() - open.started end
    end
end

-- ── the frame ────────────────────────────────────────────────────────────────────────────
local frame = CreateFrame("Frame")
frame:RegisterEvent("COMBAT_LOG_EVENT_UNFILTERED")
frame:RegisterEvent("PLAYER_ENTERING_WORLD")
frame:RegisterEvent("PARTY_MEMBERS_CHANGED")
frame:RegisterEvent("RAID_ROSTER_UPDATE")
frame:RegisterEvent("UNIT_PET")
frame:RegisterEvent("PLAYER_REGEN_DISABLED")
local lastZone
frame:SetScript("OnEvent", function()
    if not enabled() then return end
    if event == "COMBAT_LOG_EVENT_UNFILTERED" then
        on_entry()
    elseif event == "PLAYER_REGEN_DISABLED" then
        start_session()
    else
        rebuild_owners()
        if event == "PLAYER_ENTERING_WORLD" and GetCVar("damageMeterResetOnNewInstance") == "1" then
            local inInstance = IsInInstance and IsInInstance()
            local zone = GetRealZoneText and GetRealZoneText() or ""
            if inInstance and zone ~= lastZone then D.ResetAllCombatSessions() end
            lastZone = zone
        end
    end
end)

local wasEnabled = false
local tick = 0
frame:SetScript("OnUpdate", function()
    local on = enabled()
    if wasEnabled and not on then D.ResetAllCombatSessions() end
    wasEnabled = on
    if not on then return end
    tick = tick + arg1
    if tick >= 0.5 then
        tick = 0
        if open and not open.closed and not group_in_combat() then
            open.closed = true
            open.stop = GetTime()
            open.duration = open.stop - open.started
        end
    end
    if wasReset then
        wasReset = false
        __classicapi_fire("DAMAGE_METER_RESET")
    end
    if newSession then
        newSession = false
        __classicapi_fire("DAMAGE_METER_CURRENT_SESSION_UPDATED")
    end
    for dtype, ids in pairs(dirty) do
        __classicapi_fire("DAMAGE_METER_COMBAT_SESSION_UPDATED", dtype, 0)
        for id in pairs(ids) do
            __classicapi_fire("DAMAGE_METER_COMBAT_SESSION_UPDATED", dtype, id)
        end
    end
    dirty = {}
end)

-- ── reading ──────────────────────────────────────────────────────────────────────────────
local function duration_of(s)
    if not s then return 0 end
    if s == overall or s == expired then
        local d = s.duration
        if s == overall then
            d = 0
            for _, x in ipairs(sessions) do
                d = d + (x.closed and x.duration or (GetTime() - x.started))
            end
            d = d + expired.duration
        end
        return d
    end
    if s.closed then return s.duration end
    return GetTime() - s.started
end

local function session_table(s, dtype)
    local out = { combatSources = {}, maxAmount = 0, totalAmount = 0, durationSeconds = 0 }
    if not s then return out end
    local dur = duration_of(s)
    out.durationSeconds = dur
    local data = s.data[dtype] or {}
    for _, src in pairs(data) do
        local copy = {}
        for k, v in pairs(src) do if k ~= "spells" then copy[k] = v end end
        copy.amountPerSecond = dur > 0 and src.totalAmount / dur or 0
        if dtype == T.Deaths and (s == overall or s == expired) then copy.deathTimeSeconds = -1 end
        table.insert(out.combatSources, copy)
        out.totalAmount = out.totalAmount + src.totalAmount
        if src.totalAmount > out.maxAmount then out.maxAmount = src.totalAmount end
    end
    if dtype == T.Deaths then
        table.sort(out.combatSources, function(a, b) return (a.deathTimeSeconds or 0) < (b.deathTimeSeconds or 0) end)
    else
        table.sort(out.combatSources, function(a, b) return a.totalAmount > b.totalAmount end)
    end
    return out
end

local function source_table(s, dtype, guid, creatureID)
    local out = { combatSpells = {}, maxAmount = 0, totalAmount = 0 }
    if not s then return out end
    local key = creatureID and ("c" .. creatureID) or guid
    local src = key and s.data[dtype] and s.data[dtype][key]
    if not src then return out end
    local dur = duration_of(s)
    for _, sp in pairs(src.spells) do
        table.insert(out.combatSpells, {
            spellID = sp.spellID,
            totalAmount = sp.totalAmount,
            amountPerSecond = dur > 0 and sp.totalAmount / dur or 0,
            creatureName = sp.creatureName,
            overkillAmount = 0,
            isAvoidable = false,
            isDeadly = dtype == T.Deaths,
            combatSpellDetails = { unitName = sp.unitName, unitClassFilename = "", classification = "normal",
                isPet = false, isMob = sp.unitName ~= "", amount = sp.totalAmount, specIconID = 0 },
        })
        out.totalAmount = out.totalAmount + sp.totalAmount
        if sp.totalAmount > out.maxAmount then out.maxAmount = sp.totalAmount end
    end
    table.sort(out.combatSpells, function(a, b) return a.totalAmount > b.totalAmount end)
    return out
end

local function by_type(stype)
    local S = Enum.DamageMeterSessionType
    if stype == S.Overall then return overall end
    if stype == S.Expired then return expired end
    if stype == S.Current then return sessions[table.getn(sessions)] end
end

local function by_id(id)
    for _, s in ipairs(sessions) do if s.sessionID == id then return s end end
end

D.IsDamageMeterAvailable = function() return true, "" end
D.GetAvailableCombatSessions = function()
    local out = {}
    for _, s in ipairs(sessions) do
        table.insert(out, { sessionID = s.sessionID, name = s.name, durationSeconds = duration_of(s) })
    end
    return out
end
D.GetCombatSessionFromID = function(id, dtype) return session_table(by_id(id), dtype) end
D.GetCombatSessionFromType = function(stype, dtype) return session_table(by_type(stype), dtype) end
D.GetCombatSessionSourceFromID = function(id, dtype, guid, cid) return source_table(by_id(id), dtype, guid, cid) end
D.GetCombatSessionSourceFromType = function(stype, dtype, guid, cid) return source_table(by_type(stype), dtype, guid, cid) end
D.GetSessionDurationSeconds = function(stype)
    local s = by_type(stype)
    if not s then return nil end
    if (s == overall or s == expired) and table.getn(sessions) == 0 and s.duration == 0 then return nil end
    return duration_of(s)
end
D.ResetAllCombatSessions = function()
    sessions, open, nextID = {}, nil, 1
    overall = new_session(0, "")
    expired = new_session(0, "")
    dirty = {}
    wasReset = true
end

overall = new_session(0, "")
expired = new_session(0, "")
