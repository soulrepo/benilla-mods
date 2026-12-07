-- UnitXP's world commands against target_mob's wolf, 12 yd ahead of me on open ground:
-- distanceBetween and its meters (distanceBetween.cpp), behind and inSight (inSight.cpp), and the
-- target modes (targeting.cpp).

local function close(a, b, tol) return type(a) == "number" and math.abs(a - b) <= (tol or 0.05) end
local HUMAN_REACH = 1.5 -- a player's combat reach

test("distanceBetween and its meters", {
    refresh(), target_mob(),
    function(c)
        local function d(meter) return UnitXP("distanceBetween", "player", c.mob, meter) end
        local centre, ranged, aoe, chains, melee = d("Gaussian"), d(), d("AoE"), d("chains"), d("meleeAutoAttack")
        info("Gaussian", centre, "ranged", ranged, "AoE", aoe, "chains", chains, "melee", melee)
        -- The summon lands the wolf a few yards off the spot.
        check("Gaussian: the centres, 8-16 yd", centre and centre > 8 and centre < 16, centre)
        -- ranged takes both reaches off; AoE only the creature's.
        check("AoE - ranged is my reach", close(aoe and ranged and aoe - ranged, HUMAN_REACH), { aoe, ranged })
        check_eq("an unknown meter is ranged", d("noSuchMeter"), ranged)
        local reach = centre - aoe
        local want = math.max(0, centre - math.max(5, HUMAN_REACH + math.max(1.5, reach) + 4 / 3))
        check("meleeAutoAttack: flat, less the reaches and 4/3, at least 5", close(melee, want, 0.2), { melee, want })
        check("chains: less both bounding radii", chains and chains < centre and chains > centre - 3, chains)
        check_eq("by a token, the same", UnitXP("distanceBetween", "player", "target"), ranged)
        check_eq("by the mob's own side", UnitXP("distanceBetween", c.mob, "player"), ranged)
        check_eq("a unit to itself", UnitXP("distanceBetween", "player", "player"), 0)
        ClearTarget()
        check_eq("to nobody", UnitXP("distanceBetween", "player", "target"), nil)
    end,
})

-- behind(a, b): a is in b's rear. I am the one whose facing the test sets.
local function face(o)
    return {
        function()
            gm(string.format(".go xyzo %.1f %.1f %.2f %.4f", SPOT.x, SPOT.y - 12, SPOT.back_z, o))
            return 1
        end,
        until_(function() return not PlayerIsMoving() end, 3, "standing after the turn"),
    }
end

test("behind and behindThreshold", {
    refresh(), target_mob(),
    function(c)
        check_eq("the mob, before me", UnitXP("behind", c.mob, "player"), false)
        check_eq("a unit and itself", UnitXP("behind", "player", "player"), nil)
        UnitXP("behindThreshold", "set", 0)
        check_eq("with threshold 0 all is behind", UnitXP("behind", c.mob, "player"), true)
        UnitXP("behindThreshold", "set", math.pi / 2)
    end,
    face(1.5708 + math.pi),
    function(c) check_eq("my back to it", UnitXP("behind", c.mob, "player"), true) end,
})

test("inSight on open ground", {
    refresh(), target_mob(),
    function(c)
        check_eq("me and the mob", UnitXP("inSight", "player", c.mob), true)
        check_eq("the mob and me", UnitXP("inSight", c.mob, "player"), true)
        check_eq("a unit and itself", UnitXP("inSight", "player", "player"), true)
    end,
})

-- Two wolves, neither of them me: the app measures their sight at the call.
test("inSight between two units, neither of them me", {
    refresh(), target_mob(),
    function() gm(".npc summon " .. MOB.entry) return 1 end,
    function(c)
        for _ = 1, 12 do
            TargetNearestEnemy()
            local _, g = UnitExists("target")
            if g and g ~= c.mob and UnitName("target") == MOB.name and not UnitIsDead("target")
                and (not c.other or g > c.other) then
                c.other = g
            end
        end
        need("a second wolf", c.other ~= nil)
        check_eq("the two wolves", UnitXP("inSight", c.mob, c.other), true)
        check_eq("either way round", UnitXP("inSight", c.other, c.mob), true)
        check_eq("a guid nobody holds", UnitXP("inSight", c.mob, "0xF130000000000001"), nil)
        TargetUnit(c.other)
        return 0.3
    end,
    function(c) check_eq("by a token", UnitXP("inSight", "target", c.mob), true) end,
    function() gm(".die") return 0.5 end,
})

local function untargeted() return { function() ClearTarget() return 0.2 end } end
local function picks(mode, arg)
    return function(c)
        local ok = UnitXP("target", mode, arg)
        local _, g = UnitExists("target")
        check(mode .. " targets the mob", ok == true and g == c.mob, { ok, g, c.mob })
    end
end

test("target modes pick the mob", {
    refresh(), target_mob(),
    untargeted(), picks("nearestEnemy"),
    untargeted(), picks("nextEnemyInCycle"),
    untargeted(), picks("previousEnemyInCycle"),
    untargeted(), picks("nextEnemyConsideringDistance"),
    untargeted(), picks("mostHP"),
    untargeted(),
    function()
        check_eq("worldBoss: none here", UnitXP("target", "worldBoss"), false)
        check_eq("and no target", UnitExists("target"), nil)
    end,
})

test("marked targeting: nextMarkedEnemyInCycle", {
    refresh(), target_mob(),
    function(c) SetRaidTarget(c.mob, 8, 1) end, -- SuperWoW's local mark
    untargeted(),
    function(c)
        check_eq("a mark not in the order", UnitXP("target", "nextMarkedEnemyInCycle", "1"), false)
    end,
    picks("nextMarkedEnemyInCycle"),
    untargeted(), picks("previousMarkedEnemyInCycle", "8"),
    function(c) SetRaidTarget(c.mob, 0, 1) end,
})

test("no enemy: the modes answer false", {
    refresh(), target_mob(),
    function(c) TargetUnit(c.mob) return 0.3 end,
    function() gm(".die") end, -- on the target, the mob
    until_(function(c) return UnitIsDead(c.mob) end, 3, "the mob dies"),
    untargeted(),
    function()
        local ok = UnitXP("target", "nearestEnemy")
        local _, g = UnitExists("target")
        check("nearestEnemy", ok == false, { ok, g, UnitName("target") })
        ClearTarget()
        check_eq("nextEnemyInCycle", UnitXP("target", "nextEnemyInCycle"), false)
        check_eq("no target", UnitExists("target"), nil)
    end,
})
