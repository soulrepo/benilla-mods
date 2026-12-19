-- Target modes with three wolves, which world.lua's single wolf can't tell apart: the cycle's guid
-- order both ways, nearestEnemy's pick, and the distance bands (ui/lua/unitxp.lua, after
-- targeting.cpp). From where I stand, 12 yd south of the spot facing north:
--   near  2 yd ahead (summoned 10 yd south of the spot)
--   mid  17 yd ahead (5 yd north of the spot), outside the 8 yd melee band, which measures the gap
--        between the bodies, not the centres: at +2 yd a wolf that landed short sat in it
--   far  24 yd ahead (12 yd north of the spot)
-- No need() once a wolf is summoned: an abort would leave the wolves alive for world.lua, so the
-- checks only check(), and the last steps kill whichever wolves were made.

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
            check("a new wolf for " .. key, fresh, c[key])
            if not fresh then c[key] = nil end
        end,
    }
end

local function kill(key)
    return {
        function(c) if c[key] then TargetUnit(c[key]) end return 0.3 end,
        function(c)
            local _, g = UnitExists("target")
            if c[key] and g == c[key] and not UnitIsDead("target") then gm(".die") end
            return 0.3
        end,
    }
end

test("three wolves: cycle order both ways, nearest, and the melee band", {
    refresh(),
    summon_at("near", -10), summon_at("mid", 5), summon_at("far", 12),
    function(c)
        c.three = check("three different wolves", c.near and c.mid and c.far and c.near ~= c.mid
            and c.mid ~= c.far and c.near ~= c.far, { c.near, c.mid, c.far })
        gm(string.format(".go xyzo %.1f %.1f %.2f 1.5708", SPOT.x, SPOT.y - 12, SPOT.back_z))
        return 1
    end,
    until_(function() return not PlayerIsMoving() end, 3, "standing after the teleport"),
    function(c)
        if not c.three then return end
        local ok, err = pcall(function() -- a Lua error here must not skip the kills below either
            local function d(g) return UnitXP("distanceBetween", "player", g, "Gaussian") end
            local dn, dm, df = d(c.near), d(c.mid), d(c.far)
            info("centres", dn, dm, df)
            check("near < mid < far", dn and dm and df and dn < dm and dm < df, { dn, dm, df })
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
        end)
        check("no Lua error", ok, err)
    end,
    -- Kill all three, so they can't join later tests: kill(key) only .dies a living wolf I made.
    kill("near"), kill("mid"), kill("far"),
})
