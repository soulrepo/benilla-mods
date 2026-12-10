-- Completed quests on Turtle-lineage servers (ClassicAPI's src/quest/Completed.cpp):
-- QueryQuestsCompleted, GetQuestsCompleted, QUEST_QUERY_COMPLETE, C_QuestLog.IsQuestFlaggedCompleted
-- and C_QuestLog.GetAllCompletedQuestIDs. The list is asked for once per login and again after
-- each turn-in; the server answers with TWQUEST addon messages from the player, split every
-- 2000 characters, the last one shorter.

local SPLIT = 2000
local completed, incoming = {}, {}
local asked = false

local f = CreateFrame("Frame")
f:RegisterEvent("PLAYER_ENTERING_WORLD")
f:RegisterEvent("CHAT_MSG_ADDON")
f:RegisterEvent("CHAT_MSG_SYSTEM")
f:SetScript("OnEvent", function()
    if event == "PLAYER_ENTERING_WORLD" then
        if not asked then
            asked = true
            completed, incoming = {}, {}
            __classicapi_quest_query()
        end
    elseif event == "CHAT_MSG_ADDON" then
        if arg1 ~= "TWQUEST" or arg4 ~= UnitName("player") then return end
        local ids = arg2 or ""
        for id in string.gfind(ids, "%d+") do incoming[tonumber(id)] = true end
        if string.len(ids) >= SPLIT then return end
        completed, incoming = incoming, {}
        __classicapi_fire("QUEST_QUERY_COMPLETE")
    elseif event == "CHAT_MSG_SYSTEM" then
        -- "<quest> completed." after a turn-in: ask again (the server leaves repeatables out).
        local pattern = ERR_QUEST_COMPLETE_S and string.gsub(ERR_QUEST_COMPLETE_S, "%%s", ".+")
        if pattern and arg1 and string.find(arg1, "^" .. pattern .. "$") then
            __classicapi_quest_query()
        end
    end
end)

function QueryQuestsCompleted() __classicapi_quest_query() end

function GetQuestsCompleted(t)
    t = t or {}
    for id in pairs(completed) do t[id] = true end
    return t
end

C_QuestLog = C_QuestLog or {}
C_QuestLog.IsQuestFlaggedCompleted = function(id) return completed[tonumber(id) or 0] == true end
C_QuestLog.GetAllCompletedQuestIDs = function()
    local out = {}
    for id in pairs(completed) do table.insert(out, id) end
    table.sort(out)
    return out
end

-- School lockouts (CLASSICAPI_SCHOOL_LOCK from app/lockout.rs): C_LossOfControl.GetSchoolLockout
-- ([filterMask]) -> lockedMask[, seconds until every locked school is clear].
do
    local ends = {}   -- school index -> GetTime() end
    local l = CreateFrame("Frame")
    l:RegisterEvent("CLASSICAPI_SCHOOL_LOCK")
    l:SetScript("OnEvent", function() ends[arg1] = GetTime() + (arg2 or 0) / 1000 end)
    C_LossOfControl = C_LossOfControl or {}
    C_LossOfControl.GetSchoolLockout = function(filter)
        filter = tonumber(filter) or 0
        if filter == 0 then filter = 127 end
        local now, locked, longest = GetTime(), 0, 0
        for s = 0, 6 do
            local bit = 2 ^ s
            local e = ends[s]
            if math.mod(math.floor(filter / bit), 2) == 1 and e and e > now then
                locked = locked + bit
                longest = math.max(longest, e - now)
            end
        end
        if locked == 0 then return 0 end
        return locked, longest
    end
    GetSchoolLockout = GetSchoolLockout or C_LossOfControl.GetSchoolLockout
end

-- The quest cache (ui/links.rs): RequestLoadQuestByID asks for a quest as the quest log does,
-- and QUEST_DATA_LOAD_RESULT(questID, true) fires when it lands (at once when it is cached);
-- the rest are pure probes of the cache.
function C_QuestLog.RequestLoadQuestByID(id)
    if __classicapi_quest_request(id, true) then
        __classicapi_fire("QUEST_DATA_LOAD_RESULT", id, true)
    end
end
function C_QuestLog.IsQuestDataCachedByID(id)
    return (__classicapi_quest_cached(id))
end
function C_QuestLog.GetNumQuestObjectives(id)
    local _, n = __classicapi_quest_cached(id)
    return n
end
function C_QuestLog.GetQuestDetails(id)
    return __classicapi_quest_details(id)
end
do
    local inLog = C_QuestLog.GetTitleForQuestID
    function C_QuestLog.GetTitleForQuestID(id)
        local _, _, title = __classicapi_quest_cached(id)
        if title then return title end
        if inLog then return inLog(id) end
    end
end

-- GetQuestLogLeaderBoardID(objectiveIndex[, questIndex]) -> id, kind (quest/LeaderBoard.cpp):
-- the leaderboard's creature, object or item; nothing for the event or reputation line.
function GetQuestLogLeaderBoardID(obj, questIndex)
    if type(obj) ~= "number" then
        error("Usage: GetQuestLogLeaderBoardID(objectiveIndex [, questIndex])", 2)
    end
    obj = math.floor(obj)
    if obj < 1 then return end
    local row = type(questIndex) == "number" and questIndex or GetQuestLogSelection()
    local id = row and row > 0 and C_QuestLog.GetQuestIDForLogIndex(row)
    if not id or id <= 0 then return end
    return __classicapi_leaderboard(id, obj)
end
