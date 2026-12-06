-- nampower's events, each from a cast that makes it (EVENTS.md). The NP_Enable*Events switches
-- these need are on in the test home's config.

local ME = GetUnitGUID("player")
-- Recorded from the start: the tests below read these with events_since, not expect.
listen("SPELL_DAMAGE_EVENT_SELF", "UNIT_COMBAT_GUID", "UNIT_DIED", "SPELL_MISS_SELF")

test("an own instant buff: CAST, GO, AURA_CAST, BUFF_ADDED, BUFF_UPDATE_DURATION", {
    refresh(),
    gm_at("player", ".unaura 10157"), -- the body keeps it between runs
    mark(),
    function() CastSpellByName("Arcane Intellect", 1) end,
    expect("cast", "SPELL_CAST_EVENT", function(a) return a[2] == 10157 end, 2),
    expect("go", "SPELL_GO_SELF", function(a) return a[2] == 10157 end, 2),
    expect("aura", "AURA_CAST_ON_SELF", function(a) return a[1] == 10157 end, 2),
    expect("added", "BUFF_ADDED_SELF", function(a) return a[3] == 10157 end, 2),
    -- The duration packet comes before the aura is seated, so a new buff's spell reads 0 there.
    expect("dur", "BUFF_UPDATE_DURATION_SELF", function(a) return a[2] == 1800000 end, 2),
    function(c)
        local e = c.cast
        check("SPELL_CAST_EVENT (1, 10157, castType 0, my guid)",
            e and e.args[1] == 1 and e.args[3] == 0 and e.args[4] == ME, e and e.args)
        check("SPELL_GO_SELF caster is me", c.go and c.go.args[3] == ME, c.go and c.go.args)
        check("AURA_CAST_ON_SELF with a 30 min duration", c.aura and c.aura.args[8] == 1800000, c.aura and c.aura.args)
        check("BUFF_ADDED_SELF (guid, slot, 10157, stacks, level)", c.added and c.added.args[1] == ME,
            c.added and c.added.args)
        check("BUFF_UPDATE_DURATION_SELF 1800000 ms, spell 10157 or not seated", c.dur and (c.dur.args[4] == 10157 or c.dur.args[4] == 0),
            c.dur and c.dur.args)
    end,
})

-- GM mode is off: a mob a GM hits evades, and takes no damage.
test("a cast at a mob: START, DAMAGE, UNIT_COMBAT_GUID, UNIT_CASTEVENT, UNIT_DIED", {
    refresh(), target_mob(), hold_mob(), mark(),
    function() CastSpellByName("Frostbolt") end,
    expect("start", "SPELL_START_SELF", function(a) return a[2] == 25304 end, 2),
    expect("cev", "UNIT_CASTEVENT", function(a) return a[1] == ME and a[3] == "START" end, 1),
    function(c) c.mobf = function(a) return a[1] == c.mob end end,
    until_(function(c)
        c.dmg = events_since(c.t, "SPELL_DAMAGE_EVENT_SELF", c.mobf)[1]
        return c.dmg ~= nil
    end, 5),
    function(c)
        check("SPELL_START_SELF with its cast time", c.start and (c.start.args[6] or 0) > 0, c.start and c.start.args)
        check("SuperWoW's UNIT_CASTEVENT START for me", c.cev ~= nil)
        check("SPELL_DAMAGE_EVENT_SELF on the mob, from me",
            c.dmg and c.dmg.args[2] == ME and (c.dmg.args[4] or 0) > 0, c.dmg and c.dmg.args)
        local combat = events_since(c.t, "UNIT_COMBAT_GUID", c.mobf)[1]
        check("UNIT_COMBAT_GUID WOUND on the mob", combat and combat.args[2] == "WOUND", combat and combat.args)
    end,
    -- One Frostbolt kills it most times; a Fire Blast finishes it otherwise.
    function(c) if UnitExists(c.mob) and not UnitIsDead(c.mob) then CastSpellByName("Fire Blast") end end,
    until_(function(c)
        c.died = events_since(c.t, "UNIT_DIED", c.mobf)[1]
        return c.died ~= nil
    end, 4),
    function(c) check("UNIT_DIED for the mob", c.died ~= nil) end,
})

test("an immune target: SPELL_MISS_SELF", {
    refresh(), target_mob(), hold_mob(),
    function() gm(".aura 642") return 0.5 end, -- Divine Shield on the mob
    mark(),
    function() CastSpellByName("Fire Blast") end,
    expect("miss", "SPELL_MISS_SELF", nil, 3),
    function(c)
        check("SPELL_MISS_SELF (me, the mob, 10199, a miss reason)", c.miss and c.miss.args[1] == ME
            and c.miss.args[2] == c.mob and c.miss.args[3] == 10199 and (c.miss.args[4] or 0) > 0, c.miss and c.miss.args)
    end,
})

test("a channel: SPELL_CHANNEL_START and SPELL_CHANNEL_UPDATE", {
    refresh(), mark(),
    function() CastSpellByName("Evocation") end,
    expect("s", "SPELL_CHANNEL_START", nil, 2),
    expect("e", "SPELL_CHANNEL_UPDATE", function(a) return a[3] == 0 end, 11),
    function(c)
        check("SPELL_CHANNEL_START (12051, 8000 ms)", c.s and c.s.args[1] == 12051 and c.s.args[3] == 8000,
            c.s and c.s.args)
        check("SPELL_CHANNEL_UPDATE 0 at its end", c.e and c.e.time - c.t > 7, c.e and (c.e.time - c.t))
    end,
})

test("a refused cast: SPELL_FAILED_SELF", {
    function() ClearTarget() end, mark(),
    function() CastSpellByName("Frostbolt") end,
    expect("f", "SPELL_FAILED_SELF", nil, 2),
    function(c)
        check("SPELL_FAILED_SELF (25304, reason, local)", c.f and c.f.args[1] == 25304 and c.f.args[3] == 0,
            c.f and c.f.args)
    end,
})

local OTHER = { "SPELL_START_OTHER", "SPELL_GO_OTHER", "BUFF_ADDED_OTHER", "AURA_CAST_ON_OTHER",
    "SPELL_HEAL_BY_OTHER", "SPELL_HEAL_ON_SELF", "UNIT_HEALTH_GUID", "UNIT_AURA_GUID" }
listen(unpack(OTHER))

test("a party bot: other units' START/GO, BUFF_ADDED_OTHER, AURA_CAST_ON_OTHER", {
    -- A GM is untouchable: bots do not see me.
    gm_at("player", ".gm off"),
    function(c) c.gm_off = true end,
    mark(),
    function() gm(".partybot add priest") return 12 end, -- the bot joins and buffs itself
    function(c)
        check("SPELL_START_OTHER from the bot", table.getn(events_since(c.t, "SPELL_START_OTHER")) > 0)
        check("SPELL_GO_OTHER from the bot", table.getn(events_since(c.t, "SPELL_GO_OTHER")) > 0)
        check("BUFF_ADDED_OTHER", table.getn(events_since(c.t, "BUFF_ADDED_OTHER")) > 0)
        check("AURA_CAST_ON_OTHER", table.getn(events_since(c.t, "AURA_CAST_ON_OTHER")) > 0)
        check("UNIT_AURA_GUID", table.getn(events_since(c.t, "UNIT_AURA_GUID")) > 0)
    end,
    -- Its heals are not tested here: the bot heals only when it likes (never me, however hurt).
    gm_at("party1", ".partybot remove"),
})

-- A potion: my own heal on me.
local POTION = 118 -- Minor Healing Potion
test("a healing potion: SPELL_HEAL_BY_SELF and SPELL_HEAL_ON_SELF", {
    gm_at("player", ".additem " .. POTION, ".damage 500"),
    mark(),
    function()
        local bag, slot = FindPlayerItemSlot(POTION)
        need("the potion is in my bags", bag ~= nil, { bag, slot })
        UseContainerItem(bag, slot)
    end,
    expect("by", "SPELL_HEAL_BY_SELF", nil, 3),
    expect("on", "SPELL_HEAL_ON_SELF", nil, 1),
    function(c)
        check("SPELL_HEAL_BY_SELF (me, me, spell, amount > 0)", c.by and c.by.args[1] == ME and c.by.args[2] == ME
            and (c.by.args[4] or 0) > 0, c.by and c.by.args)
        check("SPELL_HEAL_ON_SELF the same heal", c.on and c.by and c.on.args[3] == c.by.args[3], c.on and c.on.args)
    end,
})
