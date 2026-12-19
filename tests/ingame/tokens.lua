-- The tokens and bubbles units.lua and casts.lua leave out: a zero guid and the later clients'
-- totemN / nameplateN name nobody (patches 0006, 0007), focustarget (0005), `owner` and `pet`
-- suffixes (0015), and the whisper bubble switch, which bubbles an incoming whisper only (0019).

local _, ME = UnitExists("player")
listen("CREATE_CHATBUBBLE", "CHAT_MSG_WHISPER", "CHAT_MSG_WHISPER_INFORM")

test("tokens that name nobody answer nil and don't raise", { function()
    for _, t in ipairs({ "0x0000000000000000", "0x0000000000000000target", "totem1", "nameplate3", "boss1" }) do
        local ok, e = pcall(UnitExists, t)
        check(t .. " does not raise", ok, e)
        check_eq(t .. " names nobody", e, nil)
        check_eq("UnitName(" .. t .. ")", (UnitName(t)), nil)
    end
end })

test("focustarget follows the focus's target", {
    target_mob(),
    until_(function() return UnitIsUnit("playertarget", "target") end, 2, "my target field follows"),
    function(c)
        FocusUnit("player")
        check_eq("focus is me", UnitName("focus"), UnitName("player"))
        check_eq("focustarget is my target", UnitName("focustarget"), MOB.name)
        check("UnitIsUnit(focustarget, mob guid)", UnitIsUnit("focustarget", c.mob))
        ClearFocus()
        check_eq("no focus, no focustarget", UnitExists("focustarget"), nil)
    end,
})

test("owner and pet suffixes on a mob with neither", {
    target_mob(),
    function(c)
        check_eq("<mob guid>owner: nobody", UnitExists(c.mob .. "owner"), nil)
        check_eq("<mob guid>pet: nobody", UnitExists(c.mob .. "pet"), nil)
        check_eq("targetowner: nobody", UnitExists("targetowner"), nil)
        check_eq("<mob guid> with another suffix is the mob", UnitName(c.mob .. "xyz"), MOB.name)
        check_eq("playerowner: nobody", UnitExists("playerowner"), nil)
    end,
})

-- A hunter party bot and its pet: the pet's owner and the bot's pet by guid. Bots don't see a GM.
-- The pet dies before the bot leaves, or it goes for the next file's wolf.
test("a hunter bot's pet: <pet guid>owner is the bot, <bot guid>pet the pet", {
    gm_at("player", ".gm off"),
    function(c) c.gm_off = true end,
    function() gm(".partybot add hunter") end,
    until_(function() return UnitExists("partypet1") end, 20, "the bot and its pet"),
    function(c)
        local _, bot = UnitExists("party1")
        local _, pet = UnitExists("partypet1")
        if not check("both have guids", bot and pet, { bot, pet }) then return end
        check_eq("<pet guid>owner is the bot", UnitName(pet .. "owner"), UnitName("party1"))
        check("UnitIsUnit(<pet guid>owner, party1)", UnitIsUnit(pet .. "owner", "party1"))
        check_eq("partypet1owner is the bot", UnitName("partypet1owner"), UnitName("party1"))
        check_eq("<bot guid>pet is the pet", UnitName(bot .. "pet"), UnitName("partypet1"))
        c.bot, c.pet = bot, pet
    end,
    function(c) if c.pet then TargetUnit(c.pet) end return 0.3 end,
    function(c)
        -- Only ever the pet: with no pet my target could still be me.
        local _, g = UnitExists("target")
        if c.pet and g == c.pet and not UnitIsDead("target") then gm(".die") end
        return 0.5
    end,
    function(c) if c.bot then TargetUnit(c.bot) end return 0.3 end,
    function(c)
        local _, g = UnitExists("target")
        if c.bot and g == c.bot then gm(".partybot remove") end
        return 0.5
    end,
})

-- A whisper to myself comes back as an incoming one, if the server allows it: that line bubbles
-- over me, the inform echo of the same whisper doesn't (patch 0019).
test("a whisper to myself: a bubble over me for the incoming line, none for the inform echo", {
    function()
        SetCVar("ChatBubbles", "1")
        SetCVar("ChatBubblesWhisper", "1")
    end,
    mark(),
    function() SendChatMessage("superwow self whisper", "WHISPER", nil, UnitName("player")) return 2 end,
    function(c)
        local incoming = events_since(c.t, "CHAT_MSG_WHISPER")[1]
        if not incoming then
            info("the server sent no whisper back to me; the incoming bubble is not tested here")
            return
        end
        check("the inform echo came too", events_since(c.t, "CHAT_MSG_WHISPER_INFORM")[1] ~= nil)
        local b = events_since(c.t, "CREATE_CHATBUBBLE")
        check_eq("one bubble, for the incoming line", table.getn(b), 1)
        check("over me", b[1] and b[1].args[2] == ME, b[1] and b[1].args)
    end,
})
