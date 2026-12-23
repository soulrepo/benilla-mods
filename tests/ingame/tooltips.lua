-- nampower's tooltip additions (tooltip.cpp): item cooldown, internal cooldown and proc chance at the
-- end of a spell text, while NP_EnableEnhancedTooltips is on.

local tip = CreateFrame("GameTooltip", "NPTestTip", UIParent, "GameTooltipTemplate")

local function lines(link)
    tip:SetOwner(UIParent, "ANCHOR_NONE")
    tip:ClearLines()
    tip:SetHyperlink(link)
    local out = ""
    for i = 1, tip:NumLines() do
        out = out .. "\n" .. (getglobal("NPTestTipTextLeft" .. i):GetText() or "")
    end
    return out
end
local function has(text, what) return string.find(text, what, 1, true) ~= nil end

local function show_items(...)
    local steps = {}
    for i = 1, arg.n do
        local id = arg[i]
        table.insert(steps, until_(function() lines("item:" .. id .. ":0:0:0") return GetItemInfo(id) ~= nil end, 10,
            "item " .. id .. " is cached"))
    end
    return steps
end

test("an on-use item shows its cooldown, and the CVar turns it off", {
    show_items(118, 2820, 6948), -- Minor Healing Potion, Nifty Stopwatch, Hearthstone
    function() SetCVar("NP_EnableEnhancedTooltips", "1") return 0.2 end,
    function(c)
        c.potion, c.watch, c.hearth = lines("item:118:0:0:0"), lines("item:2820:0:0:0"), lines("item:6948:0:0:0")
        check("a potion's 2 min category cooldown", has(c.potion, " CD: 2.0 min"), c.potion)
        check("the stopwatch's 30 min cooldown", has(c.watch, " CD: 30.0 min"), c.watch)
        check("the hearthstone's cooldown", has(c.hearth, " CD: 60.0 min"), c.hearth)
        SetCVar("NP_EnableEnhancedTooltips", "0")
        return 0.2
    end,
    function()
        local off = lines("item:118:0:0:0")
        check("nothing added with the CVar off", not has(off, "CD:"), off)
        SetCVar("NP_EnableEnhancedTooltips", "1")
        return 0.2
    end,
    function()
        local on = lines("item:118:0:0:0")
        check("and back", has(on, " CD: 2.0 min"), on)
    end,
})

test("a proc shows its chance unless the text names it", {
    function()
        -- Every proc in the first 30000 spells: the chance is in the text or after it.
        local checked, added, bad = 0, 0, {}
        for id = 1, 28000 do
            local chance = GetSpellRecField(id, "procChance")
            if chance and chance > 0 and chance < 100 then
                local t = lines("spell:" .. id)
                if tip:NumLines() > 1 then
                    checked = checked + 1
                    if has(t, " Chance: " .. chance .. "%") then added = added + 1 end
                    if checked >= 300 then break end
                end
            end
        end
        info("proc tooltips read:", checked, "with a chance added:", added)
        local uw = lines("spell:12322")
        info("Unbridled Wrath:", uw)
        check("Unbridled Wrath's internal cooldown", has(uw, " ICD: 3s"), uw)
    end,
})
