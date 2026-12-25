-- CastSpellByName(spell, unit) and SuperWoW's events: UNIT_CASTEVENT, RAW_COMBATLOG,
-- CREATE_CHATBUBBLE, GetPlayerBuffID.

local _, ME = UnitExists("player")
listen("UNIT_CASTEVENT", "RAW_COMBATLOG", "CREATE_CHATBUBBLE")
local function mine(kind, spell)
    return function(a) return a[1] == ME and a[3] == kind and (not spell or a[4] == spell) end
end

test("CastSpellByName(spell, my guid) casts on me, the target untouched", {
    refresh(), target_mob(), mark(),
    function() CastSpellByName("Arcane Intellect", ME) end,
    expect("cast", "UNIT_CASTEVENT", mine("CAST", 10157), 2),
    function(c)
        check("cast at me", c.cast and c.cast.args[2] == ME, c.cast and c.cast.args)
        check("the mob still targeted", UnitIsUnit("target", c.mob))
    end,
})

test("CastSpellByName(spell, mob guid) with no target", {
    refresh(), target_mob(), hold_mob(),
    function() ClearTarget() end, mark(),
    function(c) CastSpellByName("Frostbolt", c.mob) end,
    expect("start", "UNIT_CASTEVENT", mine("START", 25304), 2),
    function(c)
        check("UNIT_CASTEVENT START (me, the mob, 25304, 2500 ms)",
            c.start and c.start.args[2] == c.mob and c.start.args[5] == 2500, c.start and c.start.args)
        check("still no target", not UnitExists("target"))
    end,
    expect("cast", "UNIT_CASTEVENT", mine("CAST", 25304), 4),
    function(c) check("UNIT_CASTEVENT CAST at the go, 0 ms", c.cast and c.cast.args[5] == 0, c.cast and c.cast.args) end,
    -- The damage line, raw: the mob by its guid.
    expect("raw", "RAW_COMBATLOG", function(a) return a[2] and string.find(a[2], "Frostbolt", 1, true) end, 3),
    function(c)
        check("RAW_COMBATLOG (event name, text with the mob's guid)", c.raw
            and c.raw.args[1] == "CHAT_MSG_SPELL_SELF_DAMAGE" and string.find(c.raw.args[2], c.mob, 1, true) ~= nil,
            c.raw and c.raw.args)
    end,
})

test("UNIT_CASTEVENT CHANNEL with the channel's duration", {
    refresh(), mark(),
    function() CastSpellByName("Evocation") end,
    expect("ch", "UNIT_CASTEVENT", mine("CHANNEL", 12051), 2),
    function(c)
        check("CHANNEL (me, 12051, 8000 ms)", c.ch and c.ch.args[5] == 8000, c.ch and c.ch.args)
        SpellStopCasting()
    end,
    wait(1),
})

test("UNIT_CASTEVENT FAIL for a stopped cast", {
    refresh(), target_mob(), hold_mob(true), mark(),
    function() CastSpellByName("Frostbolt") return 0.5 end,
    function() SpellStopCasting() end,
    expect("fail", "UNIT_CASTEVENT", mine("FAIL", 25304), 2),
    function(c) check("FAIL (me, \"\", 25304)", c.fail and c.fail.args[2] == "", c.fail and c.fail.args) end,
})

test("UNIT_CASTEVENT MAINHAND for a mob's swing", {
    refresh(), target_mob(), hold_mob(), mark(),
    -- Rank 1 does not kill it: it comes for me and swings.
    function() CastSpellByName("Fire Blast(Rank 1)") end,
    expect("swing", "UNIT_CASTEVENT", function(a) return a[2] == ME and (a[3] == "MAINHAND" or a[3] == "OFFHAND") end, 12),
    function(c)
        check("a swing at me: (the mob, me, MAINHAND, 6603, 0)", c.swing and c.swing.args[1] == c.mob
            and c.swing.args[4] == 6603 and c.swing.args[5] == 0, c.swing and c.swing.args)
    end,
})

test("GetPlayerBuffID", {
    refresh(), function() CastSpellByName("Arcane Intellect", 1) return 1 end,
    function()
        local found
        for i = 0, 31 do
            if GetPlayerBuffID(i) == 10157 then found = i end
        end
        check("Arcane Intellect's id at its buff index", found ~= nil)
        check_eq("an empty index", GetPlayerBuffID(31), nil)
    end,
})

test("UnitBuff's spell id", {
    refresh(), function() CastSpellByName("Arcane Intellect", 1) return 1 end,
    function()
        local found
        for i = 1, 32 do
            local texture, stacks, id = UnitBuff("player", i)
            if texture and id == 10157 then found = i end
        end
        check("Arcane Intellect's id as UnitBuff's third return", found ~= nil)
    end,
})

test("CREATE_CHATBUBBLE for my /say", {
    function() SetCVar("ChatBubbles", "1") end, mark(),
    function() SendChatMessage("superwow bubble test", "SAY") end,
    expect("b", "CREATE_CHATBUBBLE", nil, 3),
    function(c)
        check("CREATE_CHATBUBBLE (a frame, my guid)", c.b and type(c.b.args[1]) == "table" and c.b.args[2] == ME,
            c.b and c.b.args)
    end,
})
