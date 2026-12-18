-- C_LootHistory (loot/History.cpp), kept the way the 3.80.2 client keeps it, from the roll
-- packets app/loothistory.rs raises as CLASSICAPI_LOOT_RAW.
--
-- A roll start adds an item while I am in a group: an item already held for the same loot and
-- slot goes first, the new one goes to the front (index 1 newest) with a row for every group
-- member in group order, LOOT_HISTORY_FULL_UPDATE fires, then the store is trimmed (past
-- numItemsToSave items, the oldest at least secondsToSave old). A roll packet stores the vote or
-- the dice on the roller's row and fires LOOT_HISTORY_ROLL_CHANGED(item, player). The result (won
-- or all passed), ignored once a winner is set, marks the item done, sorts the rows (the winner,
-- then need > greed > pass, then the higher roll, then group order) and fires
-- LOOT_HISTORY_ROLL_COMPLETE(item). A bind-on-pickup item fires LOOT_HISTORY_AUTO_SHOW(rollID, nil)
-- after its add. Leaving the world empties the store with no event.

local PASS, NEED, GREED = 0, 1, 2
local items = {}
local keep_n, keep_s = 10, 600
local pending_rolls = {}   -- START_LOOT_ROLL ids no item has claimed yet

local function find(source, slot)
    for i = 1, table.getn(items) do
        if items[i].source == source and items[i].slot == slot then return i end
    end
    return 0
end

local function trim()
    local now, removed = GetTime(), false
    while table.getn(items) > keep_n and now - items[table.getn(items)].added >= keep_s do
        table.remove(items)
        removed = true
    end
    if removed then __classicapi_fire("LOOT_HISTORY_FULL_UPDATE") end
end

local function group()
    local out = {}
    local function add(unit)
        local guid = UnitGUID(unit)
        if guid and table.getn(out) < 40 then
            local _, class = UnitClass(unit)
            table.insert(out, { guid = guid, order = table.getn(out), rollType = PASS, roll = 0,
                name = UnitName(unit), class = class })
        end
    end
    local raid = GetNumRaidMembers()
    if raid > 0 then
        for i = 1, raid do add("raid" .. i) end
    elseif GetNumPartyMembers() > 0 then
        add("player")
        for i = 1, 4 do add("party" .. i) end
    end
    return out
end

local function roll_item_id(rollID)
    local link = GetLootRollItemLink and GetLootRollItemLink(rollID)
    return link and tonumber(string.match(link, "item:(%d+)"))
end

local function claim_roll(e)
    for i = 1, table.getn(pending_rolls) do
        local id = pending_rolls[i]
        local item = roll_item_id(id)
        if item == nil or item == e.itemID then
            table.remove(pending_rolls, i)
            e.rollID = id
            return
        end
    end
end

local function sort_rows(e)
    local rank = { [NEED] = 2, [GREED] = 1 }
    local winner = e.winner
    table.sort(e.players, function(a, b)
        local aw, bw = winner ~= nil and a.guid == winner, winner ~= nil and b.guid == winner
        if aw ~= bw then return aw end
        local ra, rb = rank[a.rollType] or 0, rank[b.rollType] or 0
        if ra ~= rb then return ra > rb end
        if a.roll ~= b.roll then return a.roll > b.roll end
        return a.order < b.order
    end)
    e.winnerIdx = nil
    for i = 1, table.getn(e.players) do
        if winner and e.players[i].guid == winner then e.winnerIdx = i break end
    end
end

local function complete(source, slot, winner)
    local idx = find(source, slot)
    if idx == 0 then return end
    local e = items[idx]
    if e.winner then return end
    e.done = true
    e.winner = winner
    sort_rows(e)
    __classicapi_fire("LOOT_HISTORY_ROLL_COMPLETE", idx)
end

local f = CreateFrame("Frame")
f:RegisterEvent("CLASSICAPI_LOOT_RAW")
f:RegisterEvent("START_LOOT_ROLL")
f:RegisterEvent("PLAYER_LEAVING_WORLD")
f:SetScript("OnEvent", function()
    if event == "PLAYER_LEAVING_WORLD" then
        items, pending_rolls = {}, {}
        return
    end
    if event == "START_LOOT_ROLL" then
        for i = 1, table.getn(items) do
            local e = items[i]
            if not e.rollID and (roll_item_id(arg1) == nil or roll_item_id(arg1) == e.itemID) then
                e.rollID = arg1
                return
            end
        end
        table.insert(pending_rolls, arg1)
        return
    end
    local kind = arg1
    if kind == "START" then
        local players = group()
        if table.getn(players) == 0 then return end
        local e = { source = arg2, slot = arg3, itemID = arg4, suffix = arg5, seed = arg6,
            added = GetTime(), players = players, done = false }
        claim_roll(e)
        local old = find(e.source, e.slot)
        if old > 0 then table.remove(items, old) end
        table.insert(items, 1, e)
        __classicapi_fire("LOOT_HISTORY_FULL_UPDATE")
        trim()
        if arg7 == true then __classicapi_fire("LOOT_HISTORY_AUTO_SHOW", e.rollID or 0, nil) end
    elseif kind == "ROLL" then
        local idx = find(arg2, arg3)
        if idx == 0 then return end
        local e = items[idx]
        local row
        for i = 1, table.getn(e.players) do
            if e.players[i].guid == arg4 then row = i break end
        end
        if not row then return end
        local p, num, typ = e.players[row], arg5, arg6
        if num > 100 then
            p.rollType, p.roll = (typ == 2) and GREED or PASS, 0
        elseif typ == 0 then
            p.rollType, p.roll = NEED, 0
        else
            p.rollType, p.roll = (typ == 2) and GREED or NEED, num
        end
        p.voted = true
        __classicapi_fire("LOOT_HISTORY_ROLL_CHANGED", idx, row)
    elseif kind == "WON" then
        complete(arg2, arg3, arg4)
    elseif kind == "PASSED" then
        complete(arg2, arg3, nil)
    end
end)

C_LootHistory = C_LootHistory or {}
local L = C_LootHistory
L.GetNumItems = function() return table.getn(items) end
L.GetItem = function(i)
    local e = items[tonumber(i) or 0]
    if not e then return nil end
    local link
    local _, l = GetItemInfo(e.itemID)
    link = l
    return e.rollID or 0, link, table.getn(e.players), e.done, e.winnerIdx, false, false
end
L.GetPlayerInfo = function(i, p)
    local e = items[tonumber(i) or 0]
    local r = e and e.players[tonumber(p) or 0]
    if not r then return nil end
    local rollType = r.voted and r.rollType or nil
    if not r.voted and e.done then rollType = PASS end
    return r.name, r.class, rollType, (r.roll ~= 0) and r.roll or nil, e.winnerIdx == tonumber(p),
        r.guid == UnitGUID("player")
end
L.SetExpiration = function(n, s)
    keep_n, keep_s = tonumber(n) or keep_n, tonumber(s) or keep_s
    trim()
end
L.GetExpiration = function() return keep_n, keep_s end
L.Clear = function()
    items = {}
    __classicapi_fire("LOOT_HISTORY_FULL_UPDATE")
end
