-- QUEST_ACCEPTED(questLogIndex, questID) and QUEST_REMOVED(questID) (quest/LogEvents.cpp): the
-- quest slot's accept and remove gates. ".quest add" fills a slot as an accept does.

local QUEST = 783  -- A Threat Within

test("a quest taken fires QUEST_ACCEPTED after its line, and dropped fires QUEST_REMOVED", {
    function() listen("QUEST_ACCEPTED", "QUEST_REMOVED", "CHAT_MSG_SYSTEM") end,
    gm_at("player", ".quest remove " .. QUEST),
    wait(1.0),
    mark(),
    gm_at("player", ".quest add " .. QUEST),
    expect("acc", "QUEST_ACCEPTED", function(a) return a[2] == QUEST end, 5),
    function(c)
        need("QUEST_ACCEPTED came", c.acc ~= nil, events_since(c.t, "QUEST_ACCEPTED"))
        local index = c.acc.args[1]
        check_eq("its index names the quest", C_QuestLog.GetQuestIDForLogIndex(index), QUEST)
        local line
        for _, e in ipairs(events_since(c.t, "CHAT_MSG_SYSTEM")) do
            if string.find(e.args[1] or "", "accepted") then line = e end
        end
        check("the accept line came first", line ~= nil and line.time <= c.acc.time, events_since(c.t, "CHAT_MSG_SYSTEM"))
    end,
    mark(),
    gm_at("player", ".quest remove " .. QUEST),
    expect("rem", "QUEST_REMOVED", function(a) return a[1] == QUEST end, 5),
    function(c)
        need("QUEST_REMOVED came", c.rem ~= nil, events_since(c.t, "QUEST_REMOVED"))
        check("no second QUEST_ACCEPTED", table.getn(events_since(c.t, "QUEST_ACCEPTED")) == 0)
    end,
})
