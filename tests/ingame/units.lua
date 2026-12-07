-- Unit tokens SuperWoW adds (guids, guid..target hops, mark1-8, focus, mouseover) and the
-- functions that take units.

listen("RAID_TARGET_UPDATE", "PLAYER_FOCUS_CHANGED")

test("guid tokens and target hops", {
    refresh(), target_mob(),
    -- A hop reads my UNIT_FIELD_TARGET, which the server writes a moment after the selection
    -- ("playertarget" lags the same way).
    until_(function() return UnitIsUnit("playertarget", "target") end, 2, "my target field follows"),
    function(c)
        check_eq("UnitName(mob guid)", UnitName(c.mob), MOB.name)
        check("UnitIsUnit(mob guid, target)", UnitIsUnit(c.mob, "target"))
        local _, mine = UnitExists("player")
        check_eq("UnitName(my guid .. \"target\")", UnitName(mine .. "target"), MOB.name)
        check("UnitHealth by guid", UnitHealth(c.mob) == UnitHealth("target"))
        check_eq("CanLootUnit(a living mob)", CanLootUnit(c.mob), nil)
    end,
})

test("UnitPosition: friendly units only", {
    function()
        local x, y, z = UnitPosition("player")
        check("my position, near the spot", x and math.abs(x - SPOT.x) < 30 and math.abs(y - SPOT.y) < 30 and z ~= nil,
            { x, y, z })
    end,
    target_mob(),
    function(c) check_eq("a hostile unit has none", (UnitPosition(c.mob)), nil) end,
})

test("local raid marks: SetRaidTarget(unit, i, 1) and mark1-8", {
    target_mob(), mark(),
    function() SetRaidTarget("target", 8, 1) end,
    expect("u", "RAID_TARGET_UPDATE", nil, 2),
    function(c)
        check("RAID_TARGET_UPDATE", c.u ~= nil)
        check_eq("GetRaidTargetIndex(target)", GetRaidTargetIndex("target"), 8)
        check_eq("UnitName(mark8)", UnitName("mark8"), MOB.name)
        check("UnitIsUnit(mark8, target)", UnitIsUnit("mark8", "target"))
        SetRaidTarget("target", 0, 1)
    end,
    wait(0.5),
    function()
        check_eq("cleared", GetRaidTargetIndex("target"), nil)
        check_eq("mark8 is gone", UnitExists("mark8"), nil)
    end,
})

test("focus: FocusUnit, ClearFocus, PLAYER_FOCUS_CHANGED", {
    mark(),
    function() FocusUnit("player") end,
    expect("f", "PLAYER_FOCUS_CHANGED", nil, 1),
    function(c)
        check("PLAYER_FOCUS_CHANGED", c.f ~= nil)
        check_eq("UnitName(focus)", UnitName("focus"), UnitName("player"))
        ClearFocus()
        check_eq("cleared", UnitExists("focus"), nil)
    end,
})

test("SetMouseoverUnit", { function()
    check_eq("SetMouseoverUnit(player)", SetMouseoverUnit("player"), 1)
    check_eq("UnitName(mouseover)", UnitName("mouseover"), UnitName("player"))
    SetMouseoverUnit()
    check_eq("cleared", UnitExists("mouseover"), nil)
end })

test("TrackUnit and UntrackUnit", {
    target_mob(),
    function(c)
        check_eq("TrackUnit(player)", TrackUnit("player"), 1)
        check_eq("TrackUnit(a hostile mob)", TrackUnit(c.mob), nil)
        check_eq("UntrackUnit(all)", UntrackUnit("all"), 1)
    end,
})
