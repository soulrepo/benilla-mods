-- ClassicAPI's group events (group/Membership.cpp, group/RosterUpdate.cpp), with a party bot.

local order = {}
local g = CreateFrame("Frame")
for _, e in ipairs({ "GROUP_JOINED", "GROUP_FORMED", "GROUP_LEFT", "GROUP_ROSTER_UPDATE",
    "PARTY_MEMBERS_CHANGED", "RAID_ROSTER_UPDATE" }) do g:RegisterEvent(e) end
g:SetScript("OnEvent", function()
    table.insert(order, { event, arg1, arg2, GetTime(), GetNumPartyMembers() + GetNumRaidMembers() })
end)

local function names()
    local t = {}
    for i, e in ipairs(order) do t[i] = e[1] end
    return table.concat(t, " ")
end
local function count(name)
    local n = 0
    for _, e in ipairs(order) do if e[1] == name then n = n + 1 end end
    return n
end

test("joining a group: JOINED and FORMED ahead of the roster event, ROSTER_UPDATE after", {
    until_(function() return GetNumPartyMembers() == 0 and GetNumRaidMembers() == 0 end, 5, "alone at the start"),
    function() order = {} gm(".partybot add warrior") end,
    until_(function() return GetNumPartyMembers() > 0 end, 20, "the bot joined"),
    wait(0.5),
    function()
        -- The server signals once before the bot is in: nothing goes out for that one.
        while order[1] and order[1][1] == "PARTY_MEMBERS_CHANGED" and order[1][5] == 0 do table.remove(order, 1) end
        local first = order[1] or {}
        check_eq("first", first[1], "GROUP_JOINED")
        check_eq("category", first[2], 1)
        check_eq("partyGUID", first[3], nil)
        check("the group is there to read", (first[5] or 0) > 0, first)
        check_eq("second", order[2] and order[2][1], "GROUP_FORMED")
        check_eq("third", order[3] and order[3][1], "PARTY_MEMBERS_CHANGED")
        check_eq("JOINED once", count("GROUP_JOINED"), 1)
        check("ROSTER_UPDATE follows", count("GROUP_ROSTER_UPDATE") >= 1, names())
        check_eq("no LEFT", count("GROUP_LEFT"), 0)
        -- Once a frame at most.
        local seen = {}
        for _, e in ipairs(order) do
            if e[1] == "GROUP_ROSTER_UPDATE" then
                check("one ROSTER_UPDATE a frame", not seen[e[4]], names())
                check_eq("ROSTER_UPDATE has no payload", e[2], nil)
                seen[e[4]] = true
            end
        end
        info("join:", names())
    end,
})

test("party to raid fires no JOINED or LEFT", {
    function() order = {} ConvertToRaid() end,
    until_(function() return GetNumRaidMembers() > 0 end, 5, "a raid"),
    wait(0.5),
    function()
        check_eq("JOINED", count("GROUP_JOINED"), 0)
        check_eq("LEFT", count("GROUP_LEFT"), 0)
        check("ROSTER_UPDATE", count("GROUP_ROSTER_UPDATE") >= 1, names())
        info("convert:", names())
    end,
})

test("leaving the group: LEFT ahead of the roster event", {
    function() order = {} LeaveParty() end,
    until_(function() return GetNumPartyMembers() == 0 and GetNumRaidMembers() == 0 end, 10, "alone again"),
    wait(0.5),
    function()
        check_eq("LEFT once", count("GROUP_LEFT"), 1)
        check_eq("no JOINED", count("GROUP_JOINED"), 0)
        local at, sig
        for i, e in ipairs(order) do
            if e[1] == "GROUP_LEFT" then at = i end
            if not sig and (e[1] == "PARTY_MEMBERS_CHANGED" or e[1] == "RAID_ROSTER_UPDATE") and e[5] == 0 then sig = i end
        end
        check("LEFT ahead of the signal that shows it", at and sig and at < sig, names())
        info("leave:", names())
    end,
})
