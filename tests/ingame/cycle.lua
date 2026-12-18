-- Target modes with three wolves, which world.lua's single wolf can't tell apart: the cycle's guid
-- order both ways, nearestEnemy's pick, and the distance bands (ui/lua/unitxp.lua, after
-- targeting.cpp). From where I stand, 12 yd south of the spot facing north:
--   near  2 yd ahead (summoned 10 yd south of the spot)
--   mid  12 yd ahead (on the spot)
--   far  18 yd ahead (6 yd north of the spot)

local function go(dy, o) return string.format(".go xyzo %.1f %.1f %.2f %.4f", SPOT.x, SPOT.y + dy, SPOT.z + 3, o or 0) end

-- The newest living wolf: the highest guid.
local function newest()
    local best
    for _ = 1, 12 do
        TargetNearestEnemy()
        local _, g = UnitExists("target")
        if g and UnitName("target") == MOB.name and not UnitIsDead("target") and (not best or g > best) then best = g end
    end
    return best
end

local function summon_at(key, dy)
    return {
        function() gm(go(dy)) return 2 end, -- dropped from 3 yd up, onto whatever ground is there
        function() gm(".npc summon " .. MOB.entry) return 0.6 end,
        function(c)
            c[key] = newest()
            local fresh = c[key] ~= nil
            for _, other in ipairs({ "near", "mid", "far" }) do
                if other ~= key and c[other] == c[key] then fresh = false end
            end
            need("a new wolf for " .. key, fresh, c[key])
        end,
    }
end

test("three wolves: cycle order both ways, nearest, and the melee band", {
    refresh(),
    summon_at("near", -10), summon_at("mid", 0), summon_at("far", 6),
    function(c)
        need("three different wolves", c.near and c.mid and c.far and c.near ~= c.mid and c.mid ~= c.far
            and c.near ~= c.far, { c.near, c.mid, c.far })
        gm(string.format(".go xyzo %.1f %.1f %.2f 1.5708", SPOT.x, SPOT.y - 12, SPOT.back_z))
        return 1
    end,
    until_(function() return not PlayerIsMoving() end, 3, "standing after the teleport"),
    function(c)
        local function d(g) return UnitXP("distanceBetween", "player", g, "Gaussian") end
        info("centres", d(c.near), d(c.mid), d(c.far))
        need("the wolves sit at their distances", (d(c.near) or 99) < 5 and (d(c.mid) or 0) > 8 and (d(c.far) or 0) > d(c.mid),
            { d(c.near), d(c.mid), d(c.far) })
        ClearTarget()
        local _, g
        check_eq("nearestEnemy answers", UnitXP("target", "nearestEnemy"), true)
        _, g = UnitExists("target")
        check_eq("nearestEnemy picks the near wolf", g, c.near)

        -- The cycle goes by guid, up with next, down with previous, and wraps.
        local s = { c.near, c.mid, c.far }
        table.sort(s)
        local function from(start, mode)
            TargetUnit(start)
            UnitXP("target", mode)
            local _, got = UnitExists("target")
            return got
        end
        check_eq("next after the lowest", from(s[1], "nextEnemyInCycle"), s[2])
        check_eq("next after the middle", from(s[2], "nextEnemyInCycle"), s[3])
        check_eq("next wraps to the lowest", from(s[3], "nextEnemyInCycle"), s[1])
        check_eq("previous after the highest", from(s[3], "previousEnemyInCycle"), s[2])
        check_eq("previous wraps to the highest", from(s[1], "previousEnemyInCycle"), s[3])

        -- The near wolf is alone in the melee band (8 yd), so the banded modes keep to it.
        ClearTarget()
        UnitXP("target", "nextEnemyConsideringDistance")
        _, g = UnitExists("target")
        check_eq("with no target: the nearest", g, c.near)
        check_eq("next in the band stays on it", from(c.near, "nextEnemyConsideringDistance"), c.near)
        check_eq("previous in the band too", from(c.near, "previousEnemyConsideringDistance"), c.near)
    end,
    -- Kill all three, so they can't join later tests.
    function(c) TargetUnit(c.near) return 0.3 end, function() gm(".die") return 0.3 end,
    function(c) TargetUnit(c.mid) return 0.3 end, function() gm(".die") return 0.3 end,
    function(c) TargetUnit(c.far) return 0.3 end, function() gm(".die") return 0.3 end,
})
