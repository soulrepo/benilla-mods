-- ClassicAPI's plain functions that act on the world (ui/lua/last.lua).

local function close(name, got, want)
    check(name, type(got) == "number" and math.abs(got - want) < 0.001, tostring(got) .. " for " .. tostring(want))
end

test("last: usage errors", { function(c)
    for _, bad in ipairs({
        "TargetDirectionEnemy()", "TargetDirectionFriend('x')", "C_Loot.LootUnit()", "C_Loot.LootUnit('zz')",
        "C_Loot.LootUnitItem('0x1')", "C_Loot.LootUnitItem('zz', 1)", "GetTotemInfo()", "GetTotemInfo(5)",
        "C_NamePlateManager.GetNamePlateHitTestInsets()", "C_NamePlateManager.SetNamePlateHitTestInsets(1, 2)",
        "C_AuctionHouse.PostItem()", "C_AuctionHouse.PostItem({}, 1, 1, 1)",
    }) do
        check(bad .. " errors", not pcall(loadstring(bad)))
    end
    check_eq("no such corpse", C_Loot.LootUnitItem("0xF130000001000001", 25), false)
end })

test("last: auctions are refused", { function(c)
    local at = { bagID = 0, slotIndex = 1 }
    local function why(...) local ok, text = C_AuctionHouse.PostItem(unpack(arg)); return ok == false and text end
    check_eq("location", why({}, 1, 1, 1, 1), "itemLocation must be a { bagID, slotIndex } table")
    check_eq("duration", why(at, 7, 1, 1, 1), "invalid duration (use 1/2/3 or 120/480/1440)")
    check_eq("quantity", why(at, 1, 0, 1, 1), "quantity must be 1..255")
    check_eq("stacks", why(at, 120, 1, 0, 1), "numStacks must be >= 1")
    check_eq("bid", why(at, 3, 1, 1, 0), "bid must be >= 1")
    check_eq("closed", why(at, 3, 1, 1, 1), "auction house is not open")
end })

test("last: plate insets", { function(c)
    local P = C_NamePlateManager
    P.SetNamePlateHitTestInsets(1, 1, 2, 3, 4)
    P.SetNamePlateHitTestInsets(0, 5, 6, 7, 8)
    local l, r, t, b = P.GetNamePlateHitTestInsets(1)
    check("enemy", l == 1 and r == 2 and t == 3 and b == 4)
    l, r, t, b = P.GetNamePlateHitTestInsets(2)
    check("anything else is friendly", l == 5 and r == 6 and t == 7 and b == 8)
    P.SetNamePlateHitTestInsets(1, 0, 0, 0, 0)
    P.SetNamePlateHitTestInsets(0, 0, 0, 0, 0)
end })

test("last: totems", { function(c)
    local n = arg and 0
    local r = { GetTotemInfo(1) }
    check_eq("name", r[2], "")
    check_eq("rate", r[6], 1)
    check_eq("spell", r[7], 0)
end })

test("last: camera and swim commands", {
    function(c)
        CenterCamera()
        JumpOrAscendStart()
        AscendStop()
        SitStandOrDescendStart()
        DescendStop()
        return 1
    end,
    function(c) SitOrStand() check("alive", true) end,
})

test("last: a target asked for is not loose", { function(c)
    TargetUnit("player")
    check_eq("loose", IsTargetLoose(), false)
    ClearTarget()
    check_eq("none", IsTargetLoose(), false)
end })

test("last: a target by direction", {
    function(c)
        ClearTarget()
        c.was = GetCVar("targetNearestDistance")
        TargetDirectionFinished()
        return 0.3
    end,
    function(c)
        for i = 0, 7 do TargetDirectionFriend(i * 0.785398, 1.5) end
        return 0.3
    end,
    function(c)
        c.first = UnitExists("target") and UnitName("target")
        for i = 0, 7 do TargetDirectionFriend(i * 0.785398, 1.5) end
        return 0.3
    end,
    function(c)
        check_eq("held until finished", UnitExists("target") and UnitName("target"), c.first)
        TargetDirectionFinished()
        ClearTarget()
    end,
})

test("last: explored areas", { function(c)
    local E = C_MapExplorationInfo
    check_eq("no map", E.GetExploredAreaIDsAtPosition(nil, { x = 0.5, y = 0.5 }), nil)
    check_eq("no point", E.GetExploredAreaIDsAtPosition(12, nil), nil)
    local found, listed = nil, {}
    for _, o in ipairs(E.GetExploredMapTextures(12) or {}) do
        for _, id in ipairs(o.areaIDs or {}) do listed[id] = true end
    end
    for x = 1, 19 do
        for y = 1, 19 do
            local a = E.GetExploredAreaIDsAtPosition(12, { x = x / 20, y = y / 20 })
            if a then
                found = true
                for _, id in ipairs(a) do check("listed " .. id, type(id) == "number") end
                break
            end
        end
    end
    check("some point of Elwynn is explored, or none of it is", found or not next(listed))
end })

test("last: an item used at a unit", { function(c)
    check_eq("no unit", C_Item.UseAtUnit(6948, nil), false)
    check_eq("nobody", C_Item.UseAtUnit(6948, "party4"), false)
    check_eq("no item", C_Item.UseAtUnit(19019, "player"), false)
end })
