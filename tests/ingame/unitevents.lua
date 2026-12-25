-- ClassicAPI's unit events: UNIT_TARGET (a named slot of the unit field table), the generic power
-- events (unit/PowerEvents.cpp) and the polled range events (unit/PolledEvent.h).

local function fired(c, name, want)
    for _, e in ipairs(events_since(c.t, name)) do
        local ok = true
        for i, v in pairs(want) do
            if e.args[i] ~= v then ok = false end
        end
        if ok then return true end
    end
    return false
end

test("UNIT_TARGET fires for a unit whose target changes", {
    function() listen("UNIT_TARGET", "PLAYER_TARGET_CHANGED") end,
    target_mob(),
    mark(),
    function() ClearTarget() return 1.0 end,
    function(c)
        check("UNIT_TARGET(\"player\") on clearing the target", fired(c, "UNIT_TARGET", { "player" }),
            events_since(c.t, "UNIT_TARGET"))
    end,
    mark(),
    function(c) TargetUnit(c.mob) return 1.0 end,
    function(c)
        check("UNIT_TARGET(\"player\") on targeting", fired(c, "UNIT_TARGET", { "player" }),
            events_since(c.t, "UNIT_TARGET"))
    end,
})

test("the generic power events fire beside UNIT_MANA, with the power token", {
    function() listen("UNIT_MANA", "UNIT_MAXMANA", "UNIT_POWER_UPDATE", "UNIT_POWER_FREQUENT", "UNIT_MAXPOWER") end,
    gm_at("player", ".modify mana 9000"),
    wait(0.5),
    mark(),
    gm_at("player", ".modify mana 12000"),
    wait(0.5),
    function(c)
        check("UNIT_MANA came", fired(c, "UNIT_MANA", { "player" }))
        check("UNIT_POWER_UPDATE(\"player\", \"MANA\")", fired(c, "UNIT_POWER_UPDATE", { "player", "MANA" }),
            events_since(c.t, "UNIT_POWER_UPDATE"))
        check("UNIT_POWER_FREQUENT(\"player\", \"MANA\")", fired(c, "UNIT_POWER_FREQUENT", { "player", "MANA" }))
        check("UNIT_MAXPOWER(\"player\", \"MANA\")", fired(c, "UNIT_MAXPOWER", { "player", "MANA" }),
            events_since(c.t, "UNIT_MAXPOWER"))
        -- After the per-type event, as the DLL's observer runs after the engine's.
        local mana = events_since(c.t, "UNIT_MANA")[1]
        local power = events_since(c.t, "UNIT_POWER_UPDATE")[1]
        check("UNIT_POWER_UPDATE does not run ahead of UNIT_MANA",
            mana and power and power.time >= mana.time)
    end,
    refresh(),
})

test("a polled range event fires for a unit RegisterUnitEvent named, and only then", {
    function() listen("UNIT_IN_RANGE_UPDATE", "UNIT_DISTANCE_CHECK_UPDATE") end,
    mark(),
    wait(0.5),
    function(c)
        check("nothing polled with no unit named", table.getn(events_since(c.t, "UNIT_DISTANCE_CHECK_UPDATE")) == 0,
            events_since(c.t, "UNIT_DISTANCE_CHECK_UPDATE"))
        c.f = CreateFrame("Frame")
        c.f:RegisterUnitEvent("UNIT_DISTANCE_CHECK_UPDATE", "player")
        c.f:RegisterUnitEvent("UNIT_IN_RANGE_UPDATE", "player")
    end,
    mark(),
    wait(1.0),
    function(c)
        check("UNIT_DISTANCE_CHECK_UPDATE(\"player\", true) on the first check",
            fired(c, "UNIT_DISTANCE_CHECK_UPDATE", { "player", true }), events_since(c.t, "UNIT_DISTANCE_CHECK_UPDATE"))
        -- Once per token naming me (I may be my own target too), and not again: the answer holds.
        local mine = events_since(c.t, "UNIT_DISTANCE_CHECK_UPDATE", function(a) return a[1] == "player" end)
        check("once: the answer did not change", table.getn(mine) == 1, events_since(c.t, "UNIT_DISTANCE_CHECK_UPDATE"))
        c.f:UnregisterAllEvents()
    end,
})
