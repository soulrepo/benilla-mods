-- Events and enums ported last: a spell waiting for its ground target, a unit that can't be selected,
-- chat class colours, the Interact Key on a soft target.

listen("UNIT_SPELLCAST_RETICLE_TARGET", "UNIT_SPELLCAST_RETICLE_CLEAR", "UNIT_TARGETABLE_CHANGED",
    "UPDATE_CHAT_COLOR_NAME_BY_CLASS", "PLAYER_SOFT_TARGET_INTERACTION", "UNIT_SPELLCAST_SUCCEEDED")

local BLIZZARD = 10

test("the enums", { function(c)
    check_eq("restriction", Enum.AddOnRestrictionType.Chat, 5)
    check_eq("aspect", Enum.ForbiddenAspect.AddAnimations, 16384)
    check_eq("soft", Enum.SoftTargetEnableFlags.Any, 3)
end })

test("a spell waiting for its ground target says so, and that it was called off", {
    function() gm(".learn " .. BLIZZARD) gm(".modify mana 5000") end,
    function(c) return 1.5 end,
    function(c)
        c.t = GetTime()
        CastSpellByName("Blizzard")
        return 0.5
    end,
    function(c)
        need("targeting", SpellIsTargeting())
        local e = events_since(c.t, "UNIT_SPELLCAST_RETICLE_TARGET")
        check_eq("one", table.getn(e), 1)
        local a = e[1] and e[1].args or {}
        check_eq("unit", a[1], "player")
        check_eq("no cast yet", a[2], "")
        check("the spell", type(a[3]) == "number" and a[4] == "Blizzard", a)
        check_eq("not over", table.getn(events_since(c.t, "UNIT_SPELLCAST_RETICLE_CLEAR")), 0)
        SpellStopTargeting()
        return 0.5
    end,
    function(c)
        check_eq("cleared", table.getn(events_since(c.t, "UNIT_SPELLCAST_RETICLE_CLEAR")), 1)
    end,
})

test("a cast's id and names, as the original writes them", {
    function(c)
        c.t = GetTime()
        CastSpellByName("Frost Armor")
        return 1.5
    end,
    function(c)
        local e = events_since(c.t, "UNIT_SPELLCAST_SUCCEEDED", function(a) return a[1] == "player" end)
        need("a cast", e[1])
        local a = e[1].args
        check("castGUID", string.find(a[2], "^Cast%-3%-0%-0%-0%-" .. a[3] .. "%-%x%x%x%x%x%x%x%x%x%x$"), a)
        check("name and rank", type(a[4]) == "string" and type(a[5]) == "string", a)
    end,
})

test("SetChatColorNameByClass announces the type, and refuses an unknown one", { function(c)
    c.t = GetTime()
    SetChatColorNameByClass("guild", true)
    SetChatColorNameByClass("NOSUCHTYPE", true)
    local e = events_since(c.t, "UPDATE_CHAT_COLOR_NAME_BY_CLASS")
    check_eq("one", table.getn(e), 1)
    check("as given", e[1] and e[1].args[1] == "guild" and e[1].args[2] == true, e[1])
    check_eq("kept", ChatTypeInfo.GUILD.colorNameByClass, true)
    SetChatColorNameByClass("GUILD", false)
    check_eq("off", ChatTypeInfo.GUILD.colorNameByClass, false)
    local ok, err = pcall(SetChatColorNameByClass)
    check("usage", not ok and string.find(err, "Usage: SetChatColorNameByClass", 1, true), err)
end })

test("a loose interaction through a soft token says so", { function(c)
    TargetUnit("player")
    c.t = GetTime()
    C_PlayerInteractionManager.InteractUnit("anyinteract", false, false)
    check_eq("not when strict", table.getn(events_since(c.t, "PLAYER_SOFT_TARGET_INTERACTION")), 0)
    C_PlayerInteractionManager.InteractUnit("anyinteract")
    check_eq("loose", table.getn(events_since(c.t, "PLAYER_SOFT_TARGET_INTERACTION")), 1)
end })

test("a unit that can't be selected any more is dropped and announced", {
    -- The server hides the flag from a game master.
    function(c) gm(".gm off") return 1 end,
    function(c) TargetUnit("player") FocusUnit("player") return 0.5 end,
    function(c) c.t = GetTime() end,
    function() gm(".debug setvaluebyindex 46 int 33554440") end,
    expect("gone", "UNIT_TARGETABLE_CHANGED", function(a) return a[1] == "player" end, 3),
    function(c)
        check("no target", not UnitExists("target"))
        check("no focus", not UnitExists("focus"))
        c.t = GetTime()
    end,
    function() TargetUnit("player") end, function() gm(".debug setvaluebyindex 46 int 8") end,
    expect("back", "UNIT_TARGETABLE_CHANGED", function(a) return a[1] == "player" end, 3),
    function(c) check("announced both ways", c.gone and c.back, c) gm(".gm on") return 1 end,
})
