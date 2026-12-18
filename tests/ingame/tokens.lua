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
test("a hunter bot's pet: <pet guid>owner is the bot, <bot guid>pet the pet; a sent whisper bubbles nowhere", {
    gm_at("player", ".gm off"),
    function(c) c.gm_off = true end,
    function() gm(".partybot add hunter") end,
    until_(function() return UnitExists("party1pet") end, 20, "the bot and its pet"),
    function(c)
        local _, bot = UnitExists("party1")
        local _, pet = UnitExists("party1pet")
        need("both have guids", bot and pet, { bot, pet })
        check_eq("<pet guid>owner is the bot", UnitName(pet .. "owner"), UnitName("party1"))
        check("UnitIsUnit(<pet guid>owner, party1)", UnitIsUnit(pet .. "owner", "party1"))
        check_eq("party1petowner is the bot", UnitName("party1petowner"), UnitName("party1"))
        check_eq("<bot guid>pet is the pet", UnitName(bot .. "pet"), UnitName("party1pet"))
        c.bot = bot
        SetCVar("ChatBubbles", "1")
        SetCVar("ChatBubblesWhisper", "1")
    end,
    mark(),
    function() SendChatMessage("superwow whisper bubble test", "WHISPER", nil, UnitName("party1")) end,
    expect("inform", "CHAT_MSG_WHISPER_INFORM", nil, 3),
    wait(1),
    function(c)
        need("the whisper went out", c.inform ~= nil)
        check_eq("no bubble for a sent whisper", table.getn(events_since(c.t, "CREATE_CHATBUBBLE")), 0)
    end,
    -- A whisper to myself comes back as an incoming one, if the server allows it: that one bubbles over me.
    mark("t2"),
    function() SendChatMessage("superwow self whisper", "WHISPER", nil, UnitName("player")) return 2 end,
    function(c)
        local incoming = events_since(c.t2, "CHAT_MSG_WHISPER")[1]
        if not incoming then
            info("the server sent no whisper back to me; the incoming bubble is not tested here")
            return
        end
        local b = events_since(c.t2, "CREATE_CHATBUBBLE")
        check_eq("one bubble, for the incoming line", table.getn(b), 1)
        check("over me", b[1] and b[1].args[2] == ME, b[1] and b[1].args)
    end,
    gm_at("party1", ".partybot remove"),
})
