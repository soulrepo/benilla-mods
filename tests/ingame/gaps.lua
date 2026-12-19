-- What api.lua, events.lua and queue.lua left out: IsSpellInRange, cancelling auras, IsAuraHidden,
-- UseItemIdOrName, QueueScript, CastSpellNoQueue, the cooldown queue, and the aura, energize and
-- auto-attack events.

local ME = GetUnitGUID("player")
local QUEUED, POPPED = 2, 3
local function is(code) return function(a) return a[1] == code end end
listen("SPELL_QUEUE_EVENT", "SPELL_START_SELF", "SPELL_CAST_EVENT", "BUFF_REMOVED_SELF",
    "DEBUFF_ADDED_OTHER", "DEBUFF_REMOVED_OTHER", "AUTO_ATTACK_OTHER")

-- The slot of a spell among my auras, as GetPlayerAuraDuration numbers them; nil without it.
local function aura_slot(spell)
    for slot = 0, 47 do
        if GetPlayerAuraDuration(slot) == spell then return slot end
    end
end

test("IsSpellInRange: in range, no range, no target, me, by id", {
    refresh(), target_mob(), -- 12 yd ahead
    function(c)
        check_eq("Frostbolt (30 yd) at the mob", IsSpellInRange("Frostbolt"), 1)
        check_eq("Fire Blast (20 yd) at the mob", IsSpellInRange("Fire Blast", "target"), 1)
        check_eq("by id", IsSpellInRange(10199), 1)
        check_eq("by the mob's guid", IsSpellInRange("Frostbolt", c.mob), 1)
        check_eq("Arcane Explosion has no target to measure", IsSpellInRange("Arcane Explosion"), -1)
        check_eq("a unit at itself is in range", IsSpellInRange("Arcane Intellect", "player"), 1)
        check("a spell not in the book raises", not pcall(IsSpellInRange, "Heroic Strike"))
        check("id 0 raises", not pcall(IsSpellInRange, 0))
        ClearTarget()
        check_eq("no target: out of range", IsSpellInRange("Frostbolt"), 0)
    end,
})

test("CancelPlayerAuraSpellId and CancelPlayerAuraSlot take the buff off, BUFF_REMOVED_SELF says so", {
    refresh(), gm_at("player", ".unaura 10157"),
    function() CastSpellByName("Arcane Intellect", 1) end,
    until_(function() return aura_slot(10157) ~= nil end, 3, "Arcane Intellect on me"),
    mark(),
    function() check_eq("CancelPlayerAuraSpellId", CancelPlayerAuraSpellId(10157), 1) end,
    until_(function() return aura_slot(10157) == nil end, 3, "the buff is gone"),
    expect("rem", "BUFF_REMOVED_SELF", function(a) return a[3] == 10157 end, 2),
    function(c)
        check("BUFF_REMOVED_SELF (me, slot, 10157, stacks, level, raw slot, 1)", c.rem and c.rem.args[1] == ME
            and c.rem.args[7] == 1, c.rem and c.rem.args)
        check_eq("a missing aura answers 0", CancelPlayerAuraSpellId(10157), 0)
        check_eq("a bad id answers 0", CancelPlayerAuraSpellId(0), 0)
        check_eq("an empty slot answers 0", CancelPlayerAuraSlot(31), 0)
        return 1.6 -- the GCD
    end,
    function() CastSpellByName("Arcane Intellect", 1) end,
    until_(function(c) c.slot = aura_slot(10157) return c.slot ~= nil end, 3, "Arcane Intellect on me again"),
    function(c) check_eq("CancelPlayerAuraSlot", CancelPlayerAuraSlot(c.slot), 1) end,
    until_(function() return aura_slot(10157) == nil end, 3, "gone by its slot"),
})

test("IsAuraHidden", { function()
    check_eq("Arcane Intellect shows", IsAuraHidden(10157), nil)
    check_eq("Find Herbs (a tracking aura) is hidden", IsAuraHidden(2383), 1)
    check_eq("spell 0 is hidden", IsAuraHidden(0), 1)
    check("a non-number raises", not pcall(IsAuraHidden, "x"))
end })

local MANA_POTION = 2455 -- Minor Mana Potion
listen("SPELL_ENERGIZE_BY_SELF", "SPELL_ENERGIZE_ON_SELF")
-- A potion at full mana fails ALREADY_AT_FULL_POWER, and ".modify mana N" sets the maximum too, so
-- spend some with an instant before each potion.
local function spend_mana()
    return function()
        CastSpellByName("Arcane Explosion")
        return 1.6 -- the cast and the global cooldown
    end
end
local function below_max()
    return function()
        need("mana below max before the potion", UnitMana("player") < UnitManaMax("player"),
            { UnitMana("player"), UnitManaMax("player") })
    end
end
test("UseItemIdOrName uses a potion by id and by name; SPELL_ENERGIZE_BY_SELF and _ON_SELF", {
    refresh(), gm_at("player", ".additem " .. MANA_POTION .. " 2"),
    spend_mana(), below_max(),
    mark(),
    function() check_eq("an item I don't carry", UseItemIdOrName(999999), 0) end,
    function() check_eq("by id", UseItemIdOrName(MANA_POTION), 1) end,
    expect("by", "SPELL_ENERGIZE_BY_SELF", nil, 3),
    expect("on", "SPELL_ENERGIZE_ON_SELF", nil, 1),
    function(c)
        check("ENERGIZE_BY_SELF (me, me, spell, mana, amount > 0, not periodic)", c.by and c.by.args[1] == ME
            and c.by.args[2] == ME and c.by.args[4] == 0 and (c.by.args[5] or 0) > 0 and c.by.args[6] == 0,
            c.by and c.by.args)
        check("ENERGIZE_ON_SELF the same", c.on and c.by and c.on.args[3] == c.by.args[3], c.on and c.on.args)
    end,
    refresh(), spend_mana(), below_max(),
    mark(),
    function() check_eq("by name", UseItemIdOrName("Minor Mana Potion"), 1) end,
    expect("by2", "SPELL_ENERGIZE_BY_SELF", nil, 3),
    function(c) check("the second potion worked", c.by2 ~= nil) end,
    refresh(),
})

QS = {}
test("QueueScript runs at once outside the window, and after the cast inside it", {
    refresh(), target_mob(),
    function()
        QS.now = nil
        QueueScript("QS.now = 1")
        check_eq("outside the window: run in the call", QS.now, 1)
        CastSpellByName("Frostbolt(Rank 1)")
    end,
    cast_end_minus(250),
    mark(),
    function()
        QS.at = nil
        QueueScript("QS.at = GetTime()")
        check_eq("inside the window: not yet", QS.at, nil)
    end,
    until_(function() return QS.at ~= nil end, 3, "the queued script ran"),
    function(c)
        check("it ran once the cast and the GCD were over", QS.at and QS.at - c.t >= 0.2, QS.at and QS.at - c.t)
        return 1.5
    end,
})

test("CastSpellNoQueue: \"spellId:N\" casts, and a press in the window is not queued", {
    refresh(), target_mob(), mark(),
    function() CastSpellNoQueue("spellId:116") end,
    expect("start", "SPELL_START_SELF", function(a) return a[2] == 116 end, 2),
    function(c) check("\"spellId:116\" started Frostbolt rank 1", c.start ~= nil) end,
    cast_end_minus(250),
    mark("tq"),
    function() CastSpellNoQueue("Frostbolt(Rank 1)", "spell") return 1.5 end,
    function(c) check_eq("no SPELL_QUEUE_EVENT", table.getn(events_since(c.tq, "SPELL_QUEUE_EVENT")), 0) end,
})

-- A press refused NOT_READY with less than NP_CooldownQueueWindowMs (250) of the cooldown left is
-- queued for the cooldown's end (NP_QueueSpellsOnCooldown, on by default).
test("the cooldown queue: Fire Blast pressed just before its cooldown ends", {
    refresh(), target_mob(), hold_mob(true),
    function() CastSpellByName("Fire Blast(Rank 1)") end,
    until_(function()
        local cd = GetSpellIdCooldown(2136)
        return cd and cd.isOnCooldown == 1 and cd.cooldownRemainingMs > 0 and cd.cooldownRemainingMs < 180
    end, 10, "Fire Blast's cooldown nearly over"),
    mark(),
    function() CastSpellByName("Fire Blast(Rank 1)") end,
    expect("q", "SPELL_QUEUE_EVENT", is(QUEUED), 0.5),
    expect("p", "SPELL_QUEUE_EVENT", is(POPPED), 1),
    expect("cast", "SPELL_CAST_EVENT", function(a) return a[2] == 2136 end, 1.5),
    function(c)
        check("queued (2, 2136)", c.q and c.q.args[2] == 2136, c.q and c.q.args)
        check("popped (3, 2136)", c.p and c.p.args[2] == 2136, c.p and c.p.args)
        check("cast when the cooldown ended", c.cast ~= nil and c.cast.time - c.t < 0.5, c.cast and (c.cast.time - c.t))
    end,
})

test("a slow on a mob: DEBUFF_ADDED_OTHER, then DEBUFF_REMOVED_OTHER when it runs out", {
    refresh(), target_mob(), hold_mob(true), mark(),
    function() CastSpellByName("Frostbolt(Rank 1)") end,
    expect("add", "DEBUFF_ADDED_OTHER", function(a) return a[3] == 116 end, 4),
    function(c)
        check("DEBUFF_ADDED_OTHER (the mob, slot, 116, stacks, level, raw slot >= 32, 0)", c.add
            and c.add.args[1] == c.mob and (c.add.args[6] or 0) >= 32 and c.add.args[7] == 0, c.add and c.add.args)
    end,
    expect("rem", "DEBUFF_REMOVED_OTHER", function(a) return a[3] == 116 end, 8),
    function(c)
        check("DEBUFF_REMOVED_OTHER for the mob", c.rem and c.rem.args[1] == c.mob and c.rem.args[7] == 1,
            c.rem and c.rem.args)
        check("after the slow's duration", c.rem and c.add and c.rem.time - c.add.time >= GetSpellDuration(116) / 1000 - 0.5,
            c.rem and c.add and (c.rem.time - c.add.time))
    end,
})

test("a mob's swing at me: AUTO_ATTACK_OTHER", {
    refresh(), target_mob(), hold_mob(), mark(), -- not frozen: Rank 1 angers it, and it comes
    function() CastSpellByName("Fire Blast(Rank 1)") end,
    expect("swing", "AUTO_ATTACK_OTHER", function(a) return a[2] == ME end, 12),
    function(c)
        check("AUTO_ATTACK_OTHER (the mob, me, damage, hitInfo, victimState, 1, ...)", c.swing
            and c.swing.args[1] == c.mob and type(c.swing.args[3]) == "number" and c.swing.args[6] == 1,
            c.swing and c.swing.args)
    end,
    gm_at("player", ".modify hp " .. UnitHealthMax("player")),
})
