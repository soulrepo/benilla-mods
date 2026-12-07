-- ClassicAPI's frame layer: attributes and the click dispatch (frame/Attributes.cpp), script
-- handlers called with self, HookScript, RegisterUnitEvent, SetSize, and the tooltip scripts.

test("attributes: Set, Get, Clear", { function()
    local f = CreateFrame("Frame")
    f:SetAttribute("k", 5)
    check_eq("GetAttribute", f:GetAttribute("k"), 5)
    local seen
    f:SetScript("OnAttributeChanged", function(self, name, value) seen = { self, name, value } end)
    f:SetAttribute("k", 6)
    check("OnAttributeChanged (self, name, value)", seen and seen[1] == f and seen[2] == "k" and seen[3] == 6, seen)
    seen = nil
    f:SetAttributeNoHandler("k", 7)
    check("SetAttributeNoHandler sets it", f:GetAttribute("k") == 7 and seen == nil, seen)
    f:ClearAttribute("k")
    check_eq("ClearAttribute", f:GetAttribute("k"), nil)
end })

test("a click's type=target dispatch", {
    function() ClearTarget() end,
    function(c)
        c.b = CreateFrame("Button", "OctoTestTargetButton", UIParent)
        c.b:SetAttribute("type", "target")
        c.b:SetAttribute("unit", "player")
        c.b:Click("LeftButton")
    end,
    function() check("the click targets me", UnitIsUnit("target", "player")) end,
})

test("a click's type=spell dispatch casts on its unit", {
    refresh(), gm_at("player", ".unaura 10157"),
    function()
        local b = CreateFrame("Button", "OctoTestSpellButton", UIParent)
        b:SetAttribute("type", "spell")
        b:SetAttribute("spell", "Arcane Intellect")
        b:SetAttribute("unit", "player")
        b:Click("LeftButton")
        return 1
    end,
    function()
        local found
        for i = 1, 32 do
            local d = C_UnitAuras.GetAuraDataByIndex("player", i, "HELPFUL")
            if d and d.spellId == 10157 then found = true end
        end
        check("Arcane Intellect on me", found)
    end,
})

-- Handlers get self first; OnEvent self, event, then the event's arguments.
OCTO_UE = {}
test("OnEvent with self, HookScript, RegisterUnitEvent", {
    refresh(), target_mob(),
    function(c)
        OCTO_UE.player, OCTO_UE.target, OCTO_UE.hook = {}, {}, 0
        c.fp = CreateFrame("Frame")
        c.fp:RegisterUnitEvent("UNIT_AURA", "player")
        c.fp:SetScript("OnEvent", function(self, event, unit)
            table.insert(OCTO_UE.player, { self == c.fp, event, unit })
        end)
        c.fp:HookScript("OnEvent", function() OCTO_UE.hook = OCTO_UE.hook + 1 end)
        c.ft = CreateFrame("Frame")
        c.ft:RegisterUnitEvent("UNIT_AURA", "target")
        c.ft:SetScript("OnEvent", function(self, event, unit) table.insert(OCTO_UE.target, unit) end)
    end,
    gm_at("player", ".unaura 10157"),
    function() CastSpellByName("Arcane Intellect", 1) return 1 end,
    function(c)
        local p = OCTO_UE.player[1]
        check("the player's frame heard UNIT_AURA (self, event, unit)", p and p[1] and p[2] == "UNIT_AURA"
            and p[3] == "player", p)
        local others = 0
        for _, e in ipairs(OCTO_UE.player) do if e[3] ~= "player" then others = others + 1 end end
        check_eq("and only for the player", others, 0)
        check("HookScript ran with the handler", OCTO_UE.hook == table.getn(OCTO_UE.player), OCTO_UE.hook)
        local mine = 0
        for _, u in ipairs(OCTO_UE.target) do if u == "player" then mine = mine + 1 end end
        check_eq("the target's frame did not hear mine", mine, 0)
        c.fp:UnregisterAllEvents()
        c.ft:UnregisterAllEvents()
    end,
})

test("SetSize and the size getters", { function()
    local f = CreateFrame("Frame", nil, UIParent)
    f:SetSize(120, 40)
    -- Sizes are kept as floats in UI units: equal to a hair.
    local function near(a, b) return math.abs(a - b) < 0.01 end
    check("SetSize", near(f:GetWidth(), 120) and near(f:GetHeight(), 40), { f:GetWidth(), f:GetHeight() })
    local w, h = f:GetSize()
    check("GetSize", near(w, 120) and near(h, 40), { w, h })
end })

test("tooltips: GetUnit, GetItem, OnTooltipSetUnit", { function()
    local saw = 0
    GameTooltip:HookScript("OnTooltipSetUnit", function() saw = saw + 1 end)
    GameTooltip:SetOwner(UIParent, "ANCHOR_NONE")
    GameTooltip:SetUnit("player")
    local name, unit = GameTooltip:GetUnit()
    check("GetUnit (name, unit)", name == UnitName("player") and unit == "player", { name, unit })
    check("OnTooltipSetUnit ran", saw > 0, saw)
    local slot
    for s = 1, GetContainerNumSlots(0) do
        if C_Container.GetContainerItemID(0, s) == 6948 then slot = s end
    end
    need("a Hearthstone to show", slot ~= nil)
    GameTooltip:SetBagItem(0, slot)
    local iname, link = GameTooltip:GetItem()
    check("GetItem (name, link)", iname == "Hearthstone" and type(link) == "string"
        and string.find(link, "item:6948") ~= nil, { iname, link })
    GameTooltip:Hide()
end })
