-- NameplateMotion: 0 leaves plates on their points, 1 the stock seat, 2 ("Smart") and 3
-- ("Compact") the DLL's own solvers, which push stacked plates apart.

-- The shown plates: WorldFrame's unnamed children, as addons find them.
local function plates()
    local out = {}
    for _, f in ipairs({ WorldFrame:GetChildren() }) do
        if f:IsShown() and not f:GetName() and f:GetLeft() then
            table.insert(out, { l = f:GetLeft(), r = f:GetRight(), t = f:GetTop(), b = f:GetBottom() })
        end
    end
    return out
end

-- The closest two plates come, as a fraction of a plate's height: centres apart in y over the
-- height, or 1 or more when they sit side by side (the stock seat puts them exactly a width apart,
-- so the edges come within a rounding error).
local function closest(list)
    local least = 99
    for i = 1, table.getn(list) do
        for j = i + 1, table.getn(list) do
            local a, b = list[i], list[j]
            local h = a.t - a.b
            local apart_x = math.abs((a.l + a.r) - (b.l + b.r)) * 0.5 >= (a.r - a.l) * 0.999
            local d = apart_x and 1 or math.abs((a.t + a.b) - (b.t + b.b)) * 0.5 / h
            if d < least then least = d end
        end
    end
    return least
end

local function in_mode(mode, settle)
    return {
        function() SetCVar("NameplateMotion", mode) return settle end,
        function(c)
            local list = plates()
            c.count = table.getn(list)
            c.closest = closest(list)
        end,
    }
end

test("NameplateMotion spreads stacked plates", {
    -- Two wolves summoned on one spot and frozen there (GM Freeze), so their plates stack; they can
    -- take a step before the freeze, up to 0.4 of a height.
    function() gm(string.format(".go xyzo %.1f %.1f %.2f 0", SPOT.x, SPOT.y, SPOT.z)) return 1 end,
    function() gm(".npc summon " .. MOB.entry) gm(".npc summon " .. MOB.entry) return 0.3 end,
    function(c) TargetNearestEnemy() local _, g = UnitExists("target") c.w1 = g return 0.3 end,
    function() gm(".aura 9454") return 0.3 end,
    function(c) TargetNearestEnemy() local _, g = UnitExists("target") c.w2 = g return 0.3 end,
    function() gm(".aura 9454") return 0.3 end,
    function(c) need("two wolves", c.w1 and c.w2 and c.w1 ~= c.w2, { c.w1, c.w2 }) end,
    function() gm(string.format(".go xyzo %.1f %.1f %.2f 1.5708", SPOT.x, SPOT.y - 12, SPOT.back_z)) return 1 end,
    function() ClearTarget() ShowNameplates() end,
    in_mode("0", 0.2),
    function(c)
        need("two plates or more", c.count >= 2, c.count)
        need("Overlap (0): the plates stack", c.closest < 0.5, c.closest)
    end,
    -- Both DLL solvers stop short of touching: Compact's last spring pulls back after the push
    -- (0.8 of a height for two stacked plates), Smart's spring and push balance at about 0.8.
    in_mode("3", 0.2),
    function(c) check("Compact (3) spreads the stack", c.closest > 0.7 and c.closest < 0.95, c.closest) end,
    -- Smart eases the plates apart over frames.
    in_mode("2", 0.5),
    function(c) check("Smart (2) spreads the stack", c.closest > 0.7 and c.closest < 0.95, c.closest) end,
    in_mode("1", 0.2),
    function(c) check("stock (1) spreads the stack", c.closest >= 0.99, c.closest) end,
    in_mode("0", 0.2),
    function(c) check("Overlap (0) stacks them again", c.closest < 0.5, c.closest) end,
    function() SetCVar("NameplateMotion", "1") HideNameplates() end,
    function(c) TargetUnit(c.w1) return 0.3 end, function() gm(".die") return 0.3 end,
    function(c) TargetUnit(c.w2) return 0.3 end, function() gm(".die") return 0.3 end,
})

test("UncapSounds and InterfaceVolume take values", { function()
    SetCVar("UncapSounds", "1")
    check_eq("UncapSounds 1", GetCVar("UncapSounds"), "1")
    SetCVar("UncapSounds", "0")
    SetCVar("InterfaceVolume", "0.5")
    check_eq("InterfaceVolume 0.5", GetCVar("InterfaceVolume"), "0.5")
    SetCVar("InterfaceVolume", "1.0")
end })
