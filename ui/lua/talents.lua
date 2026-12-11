-- Talent previews (talent/Preview.cpp): points planned on the client, learned in one go.
-- Lua 5.0.
--
-- The plan maps a talent's id to its planned rank, kept only above the learned rank, which is
-- always read live. AddPreviewTalentPoints applies 3.3.5's rules to the planned state: free
-- points left, five points per tier, prerequisites at their planned rank, a rank between the
-- learned one and the last, and a removal that strands neither a planned talent needing this
-- one nor a higher tier. A change of the planned total raises PREVIEW_TALENT_POINTS_CHANGED.
-- LearnPreviewTalents sends 1.12's CMSG_LEARN_TALENT once per planned talent, at its planned
-- rank, in tab and tier order with a same-tier prerequisite first. The plan is dropped when the
-- free talent points change (CHARACTER_POINTS_CHANGED, before addons see it) and belongs to the
-- character it was made on. 1.12 has one talent group and no pet talents.

local POINTS_PER_TIER = 5
local MAX_TIERS = 16

local planned = {}
local owner

-- A talent row: { id, tab, index, tier, column, rank, max, prereqs = { {tier, column, need} } }.
local function row(tab, index)
    local id, tier, column, rank, max, prereqs = __classicapi_talent(tab, index)
    if not id then return nil end
    return { id = id, tab = tab, index = index, tier = tier, column = column,
        rank = rank, max = max, prereqs = prereqs }
end

local function rows(tab)
    local out = {}
    for i = 1, GetNumTalents(tab) or 0 do
        local r = row(tab, i)
        if r then table.insert(out, r) end
    end
    return out
end

local function at(tab, tier, column)
    for i = 1, GetNumTalents(tab) or 0 do
        local r = row(tab, i)
        if r and r.tier == tier and r.column == column then return r end
    end
end

local function free_points()
    return (UnitCharacterPoints("player")) or 0
end

-- The plan for the character on now.
local function player()
    if not UnitExists("player") then return false end
    local who = UnitGUID and UnitGUID("player") or UnitName("player")
    if who ~= owner then
        planned = {}
        owner = who
    end
    return true
end

local function preview_rank(r)
    local p = planned[r.id]
    if p and p > r.rank then return p end
    return r.rank
end

local function tab_planned(tab)
    local points = 0
    for _, r in ipairs(rows(tab)) do
        if planned[r.id] then points = points + preview_rank(r) - r.rank end
    end
    return points
end

local function group_planned()
    local points = 0
    for tab = 1, GetNumTalentTabs() or 0 do points = points + tab_planned(tab) end
    return points
end

local function set_planned(r, rank)
    if rank > r.rank then planned[r.id] = rank else planned[r.id] = nil end
end

-- 3.3.5's group argument: a number names a group, anything else the active one; only group 1.
local function is_player_group(isPet, groupIndex)
    if isPet and isPet ~= 0 then return false end
    return type(groupIndex) ~= "number" or math.floor(groupIndex) == 1
end

-- ValidatePreviewTalentPoints: whether `points` can move the planned rank, and by how much.
local function validate(r, points)
    if points == 0 then return true, 0 end
    if free_points() - group_planned() <= 0 and points > 0 then return false, 0 end
    local tier0 = r.tier - 1
    local _, _, spent = GetTalentTabInfo(r.tab)
    if (spent or 0) + tab_planned(r.tab) < tier0 * POINTS_PER_TIER then return false, 0 end
    for _, p in ipairs(r.prereqs) do
        local pre = at(r.tab, p[1], p[2])
        if pre and preview_rank(pre) < p[3] then return false, 0 end
    end
    local preview = preview_rank(r)
    local room = r.max - r.rank
    local wanted = preview + points - r.rank
    if wanted < 0 then wanted = 0 elseif wanted > room then wanted = room end
    local change = r.rank + wanted - preview
    if change == 0 then return false, 0 end
    if change > 0 then return true, change end
    -- A talent with points that needs this one at its present rank.
    for tab = 1, GetNumTalentTabs() or 0 do
        for _, other in ipairs(rows(tab)) do
            if preview_rank(other) > 0 and tab == r.tab then
                for _, p in ipairs(other.prereqs) do
                    if p[1] == r.tier and p[2] == r.column and preview + change < p[3] then
                        return false, change
                    end
                end
            end
        end
    end
    -- A higher tier with points that would no longer have enough below it.
    local tierSpent = {}
    for t = 0, MAX_TIERS - 1 do tierSpent[t] = 0 end
    for _, other in ipairs(rows(r.tab)) do
        local t = other.tier - 1
        if t >= 0 and t < MAX_TIERS then tierSpent[t] = tierSpent[t] + preview_rank(other) end
    end
    local total = 0
    for t = 0, MAX_TIERS - 1 do
        total = total + tierSpent[t] + ((t == tier0) and change or 0)
        if tierSpent[t] > 0 and t > tier0 and total - tierSpent[t] < POINTS_PER_TIER * t then
            return false, change
        end
    end
    return true, change
end

local function fire_changed(talentIndex, tabIndex, before, after)
    if after ~= before then
        __classicapi_fire("PREVIEW_TALENT_POINTS_CHANGED", talentIndex, tabIndex, 1, after - before)
    end
end

local function need_numbers(usage, a, b, c)
    if type(a) ~= "number" or (b ~= false and type(b) ~= "number") or (c ~= false and type(c) ~= "number") then
        error(usage, 3)
    end
end

function AddPreviewTalentPoints(tab, index, points, isPet, groupIndex)
    tab, index, points = tonumber(tab), tonumber(index), tonumber(points)
    need_numbers("Usage: AddPreviewTalentPoints(tabIndex, talentIndex, points[, isPet[, groupIndex]])",
        tab, index, points)
    if not player() or not is_player_group(isPet, groupIndex) then return end
    local r = row(math.floor(tab), math.floor(index))
    if not r then return end
    local before = group_planned()
    local ok, delta = validate(r, math.floor(points))
    if ok and delta ~= 0 then set_planned(r, preview_rank(r) + delta) end
    fire_changed(r.index, r.tab, before, group_planned())
end

function ResetPreviewTalentPoints(tab, isPet, groupIndex)
    tab = tonumber(tab)
    need_numbers("Usage: ResetPreviewTalentPoints(tabIndex[, isPet[, groupIndex]])", tab, false, false)
    tab = math.floor(tab)
    if not player() or tab < 1 or tab > (GetNumTalentTabs() or 0) or not is_player_group(isPet, groupIndex) then
        return
    end
    local before = group_planned()
    for _, r in ipairs(rows(tab)) do planned[r.id] = nil end
    fire_changed(0, tab, before, group_planned())
end

function ResetGroupPreviewTalentPoints(isPet, groupIndex)
    if not player() or not is_player_group(isPet, groupIndex) then return end
    local before = group_planned()
    planned = {}
    fire_changed(0, 0, before, 0)
end

function GetPreviewTalentPointsSpent(tab, isPet, groupIndex)
    tab = tonumber(tab)
    need_numbers("Usage: GetPreviewTalentPointsSpent(tabIndex[, isPet[, groupIndex]])", tab, false, false)
    tab = math.floor(tab)
    if not player() or tab < 1 or tab > (GetNumTalentTabs() or 0) or not is_player_group(isPet, groupIndex) then
        return 0
    end
    return tab_planned(tab)
end

function GetGroupPreviewTalentPointsSpent(isPet, groupIndex)
    if not player() or not is_player_group(isPet, groupIndex) then return 0 end
    return group_planned()
end

function LearnPreviewTalents(isPet)
    if not player() or (isPet and isPet ~= 0) or group_planned() <= 0 then return end
    for tab = 1, GetNumTalentTabs() or 0 do
        local pending = {}
        for _, r in ipairs(rows(tab)) do
            local rank = preview_rank(r)
            if rank > r.rank then table.insert(pending, { r = r, rank = rank }) end
        end
        -- An unsent request in this tab for one of the row's prerequisites.
        local function waits(r)
            for _, p in ipairs(r.prereqs) do
                for _, q in ipairs(pending) do
                    if not q.sent and q.r.tier == p[1] and q.r.column == p[2] then return true end
                end
            end
            return false
        end
        for tier = 1, MAX_TIERS do
            local progress = true
            while progress do
                progress = false
                for _, q in ipairs(pending) do
                    if not q.sent and q.r.tier == tier and not waits(q.r) then
                        __classicapi_learn_talent(q.r.id, q.rank)
                        q.sent = true
                        progress = true
                    end
                end
            end
        end
    end
end

C_SpecializationInfo = C_SpecializationInfo or {}

-- The talent a TalentInfoQuery names: its specializationIndex with a talentIndex, or with a
-- tier and column.
local function query_row(q)
    local tab = tonumber(q.specializationIndex)
    if not tab then return nil end
    tab = math.floor(tab)
    if tab < 1 or tab > (GetNumTalentTabs() or 0) then return nil end
    local index = tonumber(q.talentIndex)
    if index and index > 0 then return row(tab, math.floor(index)) end
    return at(tab, tonumber(q.tier) or 0, tonumber(q.column) or 0)
end

function C_SpecializationInfo.GetTalentInfo(q)
    if type(q) ~= "table" then error("Usage: local result = C_SpecializationInfo.GetTalentInfo(query)", 2) end
    if q.isInspect or q.isPet then return nil end
    if (tonumber(q.groupIndex) or 1) ~= 1 or not player() then return nil end
    local r = query_row(q)
    if not r then return nil end
    local name, icon, _, _, _, _, exceptional, meets = GetTalentInfo(r.tab, r.index)
    if not name then return nil end
    meets = meets and meets ~= 0 and true or false
    return {
        talentID = r.id, name = name, icon = icon, tier = r.tier, column = r.column,
        rank = r.rank, maxRank = r.max, meetsPrereq = meets, previewRank = preview_rank(r),
        meetsPreviewPrereq = meets, isExceptional = exceptional and exceptional ~= 0 and true or false,
    }
end

-- 3.3.5's GetTalentPrereqs: per prerequisite its tier and column, then 1 or nil for whether its
-- learned and its planned rank reach the rank needed.
function C_SpecializationInfo.GetTalentPrereqs(tab, index, isInspect, isPet, groupIndex)
    tab, index = tonumber(tab), tonumber(index)
    if not tab or not index then
        error("Usage: C_SpecializationInfo.GetTalentPrereqs(tabIndex, talentIndex[, isInspect[, isPet[, groupIndex]]])", 2)
    end
    local r = row(math.floor(tab), math.floor(index))
    if not r then return end
    local known = player() and not isInspect and is_player_group(isPet, groupIndex)
    local out, n = {}, 0
    for _, p in ipairs(r.prereqs) do
        local pre = at(r.tab, p[1], p[2])
        if pre then
            out[n + 1] = pre.tier
            out[n + 2] = pre.column
            out[n + 3] = (known and pre.rank >= p[3]) and 1 or nil
            out[n + 4] = (known and preview_rank(pre) >= p[3]) and 1 or nil
            n = n + 4
        end
    end
    return unpack(out, 1, n)
end

-- The plan is dropped when the free talent points change, before the addons' handlers run.
do
    local seen
    local f = CreateFrame("Frame")
    f:RegisterEvent("CHARACTER_POINTS_CHANGED")
    f:RegisterEvent("PLAYER_ENTERING_WORLD")
    f:SetScript("OnEvent", function()
        local now = free_points()
        if event == "CHARACTER_POINTS_CHANGED" and seen and now ~= seen then planned = {} end
        seen = now
        player()
    end)
end
