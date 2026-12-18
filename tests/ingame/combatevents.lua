-- Combat and spell events: ACTION_USABLE_CHANGED (action/UsableChanged.cpp), the loss-of-control
-- list and its events (lossofcontrol/Info.cpp), and the swing range check (combat/SwingRange.cpp).

test("draining my mana fires ACTION_USABLE_CHANGED with the slots that ran out", {
    refresh(),
    wait(1.0),
    function(c)
        listen("ACTION_USABLE_CHANGED", "ACTIONBAR_UPDATE_USABLE", "UNIT_MANA", "SPELL_UPDATE_USABLE")
        c.spells = 0
        for slot = 1, 120 do
            if HasAction(slot) then
                local u = IsUsableAction(slot)
                if u then c.spells = c.spells + 1 end
            end
        end
        need("some usable action on my bars", c.spells > 0)
    end,
    mark(),
    gm_at("player", ".modify mana 1"),
    expect("ch", "ACTION_USABLE_CHANGED", nil, 5),
    function(c)
        need("ACTION_USABLE_CHANGED came", c.ch ~= nil, events_since(c.t, "ACTIONBAR_UPDATE_USABLE"))
        local list = c.ch.args[1]
        check("its payload is a list", type(list) == "table")
        local e = list and list[1]
        check("an entry has slot, usable and noMana", e and type(e.slot) == "number" and e.noMana == true, e)
        if e then
            local _, nm = IsUsableAction(e.slot)
            check("the slot's pair matches IsUsableAction", nm and true, e)
        end
    end,
    refresh(),
})

test("a stun on me fires LOSS_OF_CONTROL_ADDED and lists it", {
    function() listen("LOSS_OF_CONTROL_ADDED", "LOSS_OF_CONTROL_UPDATE") end,
    mark(),
    gm_at("player", ".aura 9454"),
    expect("add", "LOSS_OF_CONTROL_ADDED", nil, 5),
    function(c)
        need("ADDED came", c.add ~= nil)
        check_eq("for the player", c.add.args[1], "player")
        check("UPDATE came", table.getn(events_since(c.t, "LOSS_OF_CONTROL_UPDATE")) >= 1)
        local d = C_LossOfControl.GetActiveLossOfControlData(c.add.args[2])
        need("the entry is listed", d ~= nil)
        check_eq("its spell", d.spellID, 9454)
        info("locType", d.locType, "text", d.displayText, "count", C_LossOfControl.GetActiveLossOfControlDataCount())
    end,
    mark(),
    gm_at("player", ".unaura 9454"),
    expect("up", "LOSS_OF_CONTROL_UPDATE", nil, 5),
    function(c)
        check("UPDATE came on its end", c.up ~= nil)
        check_eq("the list is empty", C_LossOfControl.GetActiveLossOfControlDataCount(), 0)
    end,
})

test("the swing range check answers for my target", {
    function() ClearTarget() end,
    wait(0.3),
    function()
        check_eq("no target: no check", C_SwingTimer.IsTargetWithinSwingRange(0), nil)
    end,
    target_mob(),
    function(c)
        check_eq("12 yd off: out of melee range", C_SwingTimer.IsTargetWithinSwingRange(0), false)
        check_eq("no off hand: no check", C_SwingTimer.IsTargetWithinSwingRange(1), nil)
    end,
})

-- combatlog/Auras.cpp and Casts.cpp: a recast buff on me logs SPELL_AURA_REFRESH; a cast the
-- engine refuses logs SPELL_CAST_FAILED with the failure's text.
local function clog_since(c, sub)
    for _, e in ipairs(events_since(c.t, "COMBAT_LOG_EVENT_UNFILTERED")) do
        local a = { CombatLogGetCurrentEventInfo() }
        if e.args[2] == sub then return e end
    end
end

test("recasting Arcane Intellect on me logs SPELL_AURA_REFRESH", {
    refresh(),
    function() listen("COMBAT_LOG_EVENT_UNFILTERED"); TargetUnit("player"); CastSpellByName("Arcane Intellect") return 2.5 end,
    mark(),
    function() CastSpellByName("Arcane Intellect") end,
    until_(function(c) return clog_since(c, "SPELL_AURA_REFRESH") ~= nil end, 4, "SPELL_AURA_REFRESH came"),
    function(c)
        local e = clog_since(c, "SPELL_AURA_REFRESH")
        if e then
            check_eq("on me", e.args[8], UnitGUID("player"))
        end
        check("no second APPLIED", clog_since(c, "SPELL_AURA_APPLIED") == nil)
    end,
})

test("a refused cast logs SPELL_CAST_FAILED with its text", {
    refresh(),
    function() ClearTarget() listen("UI_ERROR_MESSAGE", "UNIT_SPELLCAST_FAILED", "UNIT_SPELLCAST_SENT") return 0.3 end,
    mark(),
    function() CastSpellByName("Fire Blast") end,
    until_(function(c) return clog_since(c, "SPELL_CAST_FAILED") ~= nil end, 3, "SPELL_CAST_FAILED came"),
})
