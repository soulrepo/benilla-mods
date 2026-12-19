-- The cast events past SENT/START/SUCCEEDED (ui/lua/casts.lua, spell/CastEvents.cpp): STOP after a
-- finished cast, INTERRUPTED then STOP for a stopped one, CHANNEL_START/STOP, DELAYED with the
-- pushback, and UnitCastingInfo / UnitChannelInfo while each runs. pfUI's castbar reads all of them.

local FB1 = 116
local function mine(spell) return function(a) return a[1] == "player" and (not spell or a[3] == spell) end end
listen("UNIT_SPELLCAST_START", "UNIT_SPELLCAST_STOP", "UNIT_SPELLCAST_SUCCEEDED", "UNIT_SPELLCAST_INTERRUPTED",
    "UNIT_SPELLCAST_FAILED", "UNIT_SPELLCAST_DELAYED", "UNIT_SPELLCAST_CHANNEL_START",
    "UNIT_SPELLCAST_CHANNEL_STOP", "UNIT_SPELLCAST_CHANNEL_UPDATE", "UNIT_SPELLCAST_SENT")

test("a finished cast: START, UnitCastingInfo, SUCCEEDED, then STOP on the same castGUID", {
    refresh(), target_mob(), hold_mob(true), mark(),
    function() CastSpellByName("Frostbolt(Rank 1)") end,
    expect("start", "UNIT_SPELLCAST_START", mine(FB1), 2),
    function(c)
        need("START came", c.start ~= nil)
        local name, _, icon, s, e, trade, castGUID, _, id = UnitCastingInfo("player")
        check_eq("UnitCastingInfo name", name, "Frostbolt")
        check_eq("its castGUID is START's", castGUID, c.start.args[2])
        check_eq("its spellID", id, FB1)
        check("it lasts the cast time (1000 ms)", s and e and math.abs((e - s) - 1000) < 50, { s, e })
        check("an icon", type(icon) == "string", icon)
        check_eq("no channel at the same time", UnitChannelInfo("player"), nil)
    end,
    expect("done", "UNIT_SPELLCAST_SUCCEEDED", mine(FB1), 3),
    expect("stop", "UNIT_SPELLCAST_STOP", mine(FB1), 3),
    function(c)
        check("SUCCEEDED on START's castGUID", c.done and c.done.args[2] == c.start.args[2], c.done and c.done.args)
        check("STOP on START's castGUID", c.stop and c.stop.args[2] == c.start.args[2], c.stop and c.stop.args)
        check("STOP after SUCCEEDED", c.done and c.stop and c.stop.time >= c.done.time)
        check_eq("no INTERRUPTED", table.getn(events_since(c.t, "UNIT_SPELLCAST_INTERRUPTED", mine())), 0)
        check_eq("UnitCastingInfo after the cast", UnitCastingInfo("player"), nil)
    end,
    wait(1),
})

test("a stopped cast: INTERRUPTED then STOP, and no SUCCEEDED", {
    refresh(), target_mob(), hold_mob(true), mark(),
    function() CastSpellByName("Frostbolt") end, -- rank 11: 2 s, time to stop it
    expect("start", "UNIT_SPELLCAST_START", mine(), 2),
    function(c) need("START came", c.start ~= nil) return 0.4 end,
    function() SpellStopCasting() end,
    expect("int", "UNIT_SPELLCAST_INTERRUPTED", mine(), 2),
    expect("stop", "UNIT_SPELLCAST_STOP", mine(), 2),
    function(c)
        check("INTERRUPTED on START's castGUID", c.int and c.int.args[2] == c.start.args[2], c.int and c.int.args)
        check("STOP on START's castGUID", c.stop and c.stop.args[2] == c.start.args[2], c.stop and c.stop.args)
        check("STOP after INTERRUPTED", c.int and c.stop and c.stop.time >= c.int.time)
        check_eq("UnitCastingInfo is cleared", UnitCastingInfo("player"), nil)
        return 2
    end,
    function(c) check_eq("no SUCCEEDED", table.getn(events_since(c.t, "UNIT_SPELLCAST_SUCCEEDED", mine())), 0) end,
})

-- 1.12's SpellStopCasting (0x6e6e80) never cancels a channel, and ClassicAPI adds nothing there:
-- the channel runs on. Another cast does: vmangos breaks the channel for it (SetCurrentCastedSpell),
-- sending SMSG_SPELL_FAILED_OTHER and clearing UNIT_CHANNEL_SPELL, no MSG_CHANNEL_UPDATE(0).
-- (A scripted Jump() doesn't: the client's channel cancel takes only a real move press.)
test("a channel: CHANNEL_START, UnitChannelInfo, SpellStopCasting leaves it, another cast stops it", {
    refresh(), mark(),
    function() CastSpellByName("Evocation") end,
    expect("start", "UNIT_SPELLCAST_CHANNEL_START", mine(12051), 2),
    function(c)
        need("CHANNEL_START came", c.start ~= nil)
        local name, _, _, s, e, _, _, id = UnitChannelInfo("player")
        check_eq("UnitChannelInfo name", name, "Evocation")
        check_eq("its spellID", id, 12051)
        check("it lasts 8 s", s and e and math.abs((e - s) - 8000) < 100, { s, e })
        check_eq("no cast at the same time", UnitCastingInfo("player"), nil)
        check_eq("no plain START for a channel", table.getn(events_since(c.t, "UNIT_SPELLCAST_START", mine())), 0)
        return 0.6 -- past the frame CHANNEL_START came in
    end,
    function(c)
        -- Upstream's order (spell/CastEvents.cpp): SENT, CHANNEL_START, SUCCEEDED, on one castGUID.
        local succ = events_since(c.t, "UNIT_SPELLCAST_SUCCEEDED", mine(12051))
        local sent = events_since(c.t, "UNIT_SPELLCAST_SENT", function(a) return a[1] == "player" and a[4] == 12051 end)
        check_eq("one SUCCEEDED", table.getn(succ), 1)
        check("SUCCEEDED at or after CHANNEL_START", succ[1] and succ[1].time >= c.start.time, succ[1] and succ[1].time)
        check_eq("SUCCEEDED on CHANNEL_START's castGUID", succ[1] and succ[1].args[2], c.start.args[2])
        local ok_order = true
        for _, e in ipairs(events_since(c.t, nil, function(a) return a[1] == "player" and a[3] == 12051 end)) do
            if e.name == "UNIT_SPELLCAST_CHANNEL_START" then break end
            if e.name == "UNIT_SPELLCAST_SUCCEEDED" then ok_order = false end
        end
        check("no SUCCEEDED before CHANNEL_START", ok_order)
        check_eq("SENT on the same castGUID", sent[1] and sent[1].args[3], c.start.args[2])
        return 0.4
    end,
    mark("t1"),
    function() SpellStopCasting() return 1 end,
    function(c)
        check_eq("SpellStopCasting: no CHANNEL_STOP",
            table.getn(events_since(c.t1, "UNIT_SPELLCAST_CHANNEL_STOP", mine())), 0)
        check_eq("SpellStopCasting: still channelling", UnitChannelInfo("player"), "Evocation")
    end,
    mark("t2"),
    function() CastSpellByName("Arcane Explosion") end, -- past the global cooldown by now
    expect("stop", "UNIT_SPELLCAST_CHANNEL_STOP", mine(12051), 2, "t2"),
    function(c)
        check("CHANNEL_STOP on the channel's castGUID", c.stop and c.stop.args[2] == c.start.args[2],
            c.stop and c.stop.args)
        check_eq("UnitChannelInfo is cleared", UnitChannelInfo("player"), nil)
        check_eq("a channel stop is no plain STOP", table.getn(events_since(c.t2, "UNIT_SPELLCAST_STOP", mine())), 0)
        check_eq("nor INTERRUPTED", table.getn(events_since(c.t2, "UNIT_SPELLCAST_INTERRUPTED", mine())), 0)
    end,
})

-- Conjure Water: a 3 s cast at nobody, so a wolf's blows push it back. Stopped once it is pushed,
-- so no water is made.
test("a cast pushed back by a blow: DELAYED, and UnitCastingInfo's end moves", {
    refresh(), target_mob(), hold_mob(), -- not frozen: it comes for me
    function() CastSpellByName("Fire Blast(Rank 1)") return 1.6 end,
    mark(),
    until_(function(c)
        -- Keep a Conjure Water running until a blow lands in one.
        local d = events_since(c.t, "UNIT_SPELLCAST_DELAYED", mine())[1]
        if d then c.delayed = d return true end
        -- The cast's end as its START set it, before any pushback.
        local _, _, _, _, e, _, g = UnitCastingInfo("player")
        if g then
            if c.g ~= g then c.g, c.first_end = g, e end
        elseif not c.retry_at or GetTime() > c.retry_at then
            CastSpellByName("Conjure Water")
            c.retry_at = GetTime() + 1
        end
        return false
    end, 20, "a blow pushed the cast back"),
    function(c)
        need("DELAYED came", c.delayed ~= nil)
        local _, _, _, s, e, _, castGUID, _, _, _, delay = UnitCastingInfo("player")
        check_eq("DELAYED on the running cast's castGUID", c.delayed.args[2], castGUID)
        check_eq("the cast whose end was noted", castGUID, c.g)
        check("the end moved later", e and c.first_end and e > c.first_end, { e, c.first_end })
        check("the 11th value counts the pushback", (delay or 0) > 0, delay)
        SpellStopCasting()
    end,
    wait(0.5),
})

-- UPDATE_SHAPESHIFT_FORM (unit/ShapeshiftForm.cpp): a mage has no forms, so the GM puts Cat Form's
-- aura on it; the form byte changes all the same. Only check(), never need(), past the first
-- .aura: the closing .unaura must always run, or Cat Form stays on the rig for the next file.
test("a form change fires UPDATE_SHAPESHIFT_FORM once each way", {
    function() listen("UPDATE_SHAPESHIFT_FORM") end,
    gm_at("player", ".unaura 768"), wait(0.5),
    mark(),
    gm_at("player", ".aura 768"),
    expect("on", "UPDATE_SHAPESHIFT_FORM", nil, 3),
    wait(0.5),
    function(c)
        check("it fired on the change", c.on ~= nil, GetShapeshiftFormID())
        check_eq("once", table.getn(events_since(c.t, "UPDATE_SHAPESHIFT_FORM")), 1)
        check_eq("GetShapeshiftFormID is cat (1)", GetShapeshiftFormID(), 1)
    end,
    mark("t2"),
    gm_at("player", ".unaura 768"),
    expect("off", "UPDATE_SHAPESHIFT_FORM", nil, 3, "t2"),
    function(c)
        check("it fired on the way back", c.off ~= nil)
        check_eq("no form", GetShapeshiftFormID(), 0)
    end,
})
