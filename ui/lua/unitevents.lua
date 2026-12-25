-- ClassicAPI's unit events that ride 1.12's own events.
--
-- UNIT_CONNECTION(unit, isConnected) for the group list (Group::MemberEvents' AddMemberSite and
-- RaidRosterSite): a member whose online bit flipped as the list was stored, once per token
-- naming it, after the roster is in place. A stats packet's flips are app/unitevents.rs's; both
-- keep the bits below current, so neither fires a flip the other did.
--
-- UNIT_POWER_UPDATE / UNIT_POWER_FREQUENT ("player", "COMBO_POINTS") beside 1.12's own
-- PLAYER_COMBO_POINTS (target/ComboPoints.cpp: an observer on the same byte).

local online = {}   -- guid -> last known online bit

local function each_token(guid, f)
    local tokens = { __classicapi_unit_tokens(guid) }
    for i = 1, table.getn(tokens) do f(tokens[i]) end
end

local function scan(prefix, n)
    for i = 1, n do
        local unit = prefix .. i
        local guid = UnitGUID(unit)
        if guid then
            local now = UnitIsConnected(unit) and true or false
            local was = online[guid]
            online[guid] = now
            if was ~= nil and was ~= now then
                each_token(guid, function(t) __classicapi_fire("UNIT_CONNECTION", t, now) end)
                __classicapi_guid_fire("UNIT_CONNECTION", guid, now)
            end
        end
    end
end

local f = CreateFrame("Frame")
f:RegisterEvent("PARTY_MEMBERS_CHANGED")
f:RegisterEvent("RAID_ROSTER_UPDATE")
f:RegisterEvent("UNIT_CONNECTION")
f:RegisterEvent("PLAYER_COMBO_POINTS")
f:RegisterEvent("PLAYER_ENTERING_WORLD")
f:SetScript("OnEvent", function()
    if event == "UNIT_CONNECTION" then
        local guid = UnitGUID(arg1)
        if guid then online[guid] = arg2 and true or false end
    elseif event == "PLAYER_COMBO_POINTS" then
        __classicapi_fire("UNIT_POWER_UPDATE", "player", "COMBO_POINTS")
        __classicapi_fire("UNIT_POWER_FREQUENT", "player", "COMBO_POINTS")
    elseif event == "PLAYER_ENTERING_WORLD" then
        online = {}
        scan("party", 4)
        scan("raid", 40)
    elseif GetNumRaidMembers() > 0 then
        scan("raid", 40)
    else
        scan("party", 4)
    end
end)

-- PLAYER_LEVEL_CHANGED(oldLevel, newLevel, true) (unit/LevelChanged.cpp): the player's level field
-- moved, from the level known since the world was entered.
do
    local known = 0
    local g = CreateFrame("Frame")
    g:RegisterEvent("PLAYER_ENTERING_WORLD")
    g:RegisterEvent("UNIT_LEVEL")
    g:SetScript("OnEvent", function()
        if event == "UNIT_LEVEL" and arg1 ~= "player" then return end
        local old, new = known, UnitLevel("player") or 0
        known = new
        if event == "UNIT_LEVEL" and old ~= 0 and new ~= old then
            __classicapi_fire("PLAYER_LEVEL_CHANGED", old, new, true)
        end
    end)
end

-- UNIT_IN_RANGE_UPDATE(unit, isInRange) and UNIT_DISTANCE_CHECK_UPDATE(unit, isInDistance), as
-- Unit::PolledEvent polls them every frame: the units are the tokens frames named with
-- RegisterUnitEvent for the event (a plain RegisterEvent names none) and RegisterGUIDEvent's GUIDs; the answer is kept per
-- GUID, its first check fires and later ones fire on a change; a fire goes out once per token
-- naming the GUID then. The answers are cleared behind every loading screen.
--
-- In range is UnitInRange's first return (Unit::Range::InRange). In distance is within 250 yards
-- for you and the group's units (Group::Roster::IsGroupUnit), any other unit being in distance,
-- as is a unit with no position.

local function is_group_unit(unit)
    if UnitIsUnit(unit, "player") or UnitIsUnit(unit, "pet") then return true end
    if UnitInParty(unit) or UnitInRaid(unit) then return true end
    for i = 1, 4 do if UnitIsUnit(unit, "partypet" .. i) then return true end end
    for i = 1, GetNumRaidMembers() do
        if UnitIsUnit(unit, "raidpet" .. i) then return true end
    end
    return false
end

local function in_range(unit)
    local yes = UnitInRange(unit)
    return yes and true or false
end

local function in_distance(unit)
    if not is_group_unit(unit) or UnitIsUnit(unit, "player") then return true end
    local d = __unitxp_distance and __unitxp_distance("player", unit, "Gaussian")
    if not d then return true end
    return d * d < 62500
end

local polled = {
    { event = "UNIT_IN_RANGE_UPDATE", check = in_range, answers = {} },
    { event = "UNIT_DISTANCE_CHECK_UPDATE", check = in_distance, answers = {} },
}

local poll = CreateFrame("Frame")
poll:RegisterEvent("PLAYER_ENTERING_WORLD")
poll:RegisterEvent("PLAYER_LEAVING_WORLD")
poll:SetScript("OnEvent", function()
    for _, p in ipairs(polled) do p.answers = {} end
    if event == "PLAYER_LEAVING_WORLD" then poll:Hide() else poll:Show() end
end)
poll:SetScript("OnUpdate", function()
    for _, p in ipairs(polled) do
        local units = { __classicapi_unit_event_units(p.event) }
        for _, guid in ipairs(__classicapi_guid_event_units(p.event)) do table.insert(units, guid) end
        local seen = {}
        for i = 1, table.getn(units) do
            local guid = UnitGUID(units[i])
            if guid and not seen[guid] then
                seen[guid] = true
                local now = p.check(units[i])
                if p.answers[guid] ~= now then
                    p.answers[guid] = now
                    each_token(guid, function(t) __classicapi_fire(p.event, t, now) end)
                    __classicapi_guid_fire(p.event, guid, now)
                end
            end
        end
    end
end)

-- QUEST_ACCEPTED(questLogIndex, questID) (quest/LogEvents.cpp): the slot's accept gate, after its
-- "Quest accepted" line, once the quest is in the log. On a cold quest cache the line waits for the
-- quest's data, and so does the event: it fires when the quest shows up in the log.
local waiting = {}   -- questID -> true

local function log_index(id)
    for i = 1, GetNumQuestLogEntries() do
        if C_QuestLog.GetQuestIDForLogIndex(i) == id then return i end
    end
end

local function try_accepted(id)
    local index = log_index(id)
    if not index then return false end
    waiting[id] = nil
    __classicapi_fire("QUEST_ACCEPTED", index, id)
    return true
end

local q = CreateFrame("Frame")
q:RegisterEvent("CLASSICAPI_QUEST_ACCEPTED")
q:RegisterEvent("QUEST_LOG_UPDATE")
q:RegisterEvent("QUEST_REMOVED")
q:RegisterEvent("PLAYER_LEAVING_WORLD")
q:SetScript("OnEvent", function()
    if event == "CLASSICAPI_QUEST_ACCEPTED" then
        if not try_accepted(arg1) then waiting[arg1] = true end
    elseif event == "QUEST_LOG_UPDATE" then
        for id in pairs(waiting) do try_accepted(id) end
    elseif event == "QUEST_REMOVED" then
        waiting[arg1] = nil
    else
        waiting = {}
    end
end)

-- BAG_UPDATE_DELAYED (bag/UpdateDelayed.cpp): once per frame in which any BAG_UPDATE fired, after
-- them all; held while out of the world, and fired once the world is entered.
do
    local dirty, in_world = false, false
    local b = CreateFrame("Frame")
    b:RegisterEvent("BAG_UPDATE")
    b:RegisterEvent("PLAYER_ENTERING_WORLD")
    b:RegisterEvent("PLAYER_LEAVING_WORLD")
    b:SetScript("OnEvent", function()
        if event == "BAG_UPDATE" then
            dirty = true
        elseif event == "PLAYER_ENTERING_WORLD" then
            in_world = true
        else
            in_world = false
        end
    end)
    b:SetScript("OnUpdate", function()
        if dirty and in_world then
            dirty = false
            __classicapi_fire("BAG_UPDATE_DELAYED")
        end
    end)
end

-- ACTION_USABLE_CHANGED(changes) (action/UsableChanged.cpp): after a bulk usable refresh's
-- ACTIONBAR_UPDATE_USABLE, the slots whose usable / noMana pair changed, as { slot, usable,
-- noMana } entries in one list refilled for every fire. The pairs the bar's cache held are kept
-- here; a single slot's refresh (ACTIONBAR_SLOT_CHANGED) stores its pair without the event.
-- Deviation: it fires from this frame's ACTIONBAR_UPDATE_USABLE handler, so a frame registered
-- after this one sees it before its own ACTIONBAR_UPDATE_USABLE.
do
    local usable, nomana = {}, {}
    local list = {}
    local function pair(slot)
        local u, n = IsUsableAction(slot)
        return u and true or false, n and true or false
    end
    local top = 120   -- the highest slot ever occupied
    local function reach()
        top = math.max(top, __classicapi_top_slot())
        return top
    end
    local function seat()
        for slot = 1, reach() do usable[slot], nomana[slot] = pair(slot) end
    end
    local a = CreateFrame("Frame")
    a:RegisterEvent("ACTIONBAR_UPDATE_USABLE")
    a:RegisterEvent("ACTIONBAR_SLOT_CHANGED")
    a:RegisterEvent("PLAYER_ENTERING_WORLD")
    a:SetScript("OnEvent", function()
        if event == "PLAYER_ENTERING_WORLD" then
            seat()
        elseif event == "ACTIONBAR_SLOT_CHANGED" then
            local slot = arg1
            if slot and slot >= 1 and slot <= 360 then usable[slot], nomana[slot] = pair(slot) end
        else
            local n = 0
            for slot = 1, reach() do
                local u, m = pair(slot)
                if u ~= (usable[slot] or false) or m ~= (nomana[slot] or false) then
                    usable[slot], nomana[slot] = u, m
                    n = n + 1
                    local e = list[n]
                    if type(e) ~= "table" then e = {}; list[n] = e end
                    e.slot, e.usable, e.noMana = slot, u, m
                end
            end
            for i = table.getn(list), n + 1, -1 do list[i] = nil end
            table.setn(list, n)
            if n > 0 then __classicapi_fire_table("ACTION_USABLE_CHANGED", list) end
        end
    end)
end
