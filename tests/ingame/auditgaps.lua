-- The audit's gaps: PLAYER_IN_COMBAT_CHANGED, UNIT_SPELLCAST_FAILED, FontString:GetStringHeight,
-- GameTooltip:SetAnchorType and the dressing room's UndressSlot / GetItemTransmogInfo /
-- OnDressModel.

test("GetStringHeight is a line's height, more once wrapped, 0 for no text", {
    function(c)
        local f = CreateFrame("Frame", nil, UIParent)
        f:SetWidth(60) f:SetHeight(200) f:SetPoint("CENTER", 0, 0)
        local fs = f:CreateFontString(nil, "ARTWORK", "GameFontNormal")
        fs:SetPoint("TOPLEFT", 0, 0) fs:SetWidth(60)
        fs:SetText("one")
        c.one = fs:GetStringHeight()
        fs:SetText("a much longer line that has to wrap a few times at sixty")
        c.many = fs:GetStringHeight()
        fs:SetText("")
        c.none = fs:GetStringHeight()
        local _, h = fs:GetFont()
        check("one line is about the font's height", c.one > 0 and math.abs(c.one - h) < h * 0.6, { c.one, h })
        check("wrapped is taller", c.many > c.one * 1.5, c)
        check_eq("no text", c.none, 0)
    end,
})

test("SetAnchorType re-anchors an owned tooltip and keeps its lines", {
    function()
        GameTooltip:SetOwner(UIParent, "ANCHOR_RIGHT")
        GameTooltip:SetText("hello")
        GameTooltip:Show()
        GameTooltip:SetAnchorType("ANCHOR_BOTTOMLEFT", 2, 3)
        check_eq("its anchor", GameTooltip:GetAnchorType(), "ANCHOR_BOTTOMLEFT")
        check_eq("its text", GameTooltipTextLeft1:GetText(), "hello")
        GameTooltip:Hide()
        GameTooltip:SetAnchorType("ANCHOR_TOP")
        check_eq("no owner, no change", GameTooltip:GetAnchorType(), "ANCHOR_NONE")
    end,
})

test("a refused cast fires UNIT_SPELLCAST_FAILED, not INTERRUPTED", {
    refresh(),
    function() ClearTarget() listen("UNIT_SPELLCAST_FAILED", "UNIT_SPELLCAST_INTERRUPTED", "UNIT_SPELLCAST_FAILED_QUIET") end,
    mark(),
    function() CastSpellByName("Fire Blast") end,
    expect("f", "UNIT_SPELLCAST_FAILED", nil, 3),
    function(c)
        need("FAILED came", c.f ~= nil)
        check_eq("for the player", c.f.args[1], "player")
        check("a castGUID", type(c.f.args[2]) == "string" and c.f.args[2] ~= "", c.f.args)
        check_eq("no INTERRUPTED", table.getn(events_since(c.t, "UNIT_SPELLCAST_INTERRUPTED")), 0)
    end,
})

test("the dressing room undresses one slot and reports it", {
    function(c)
        need("the dressing room", DressUpFrame and DressUpModel)
        ShowUIPanel(DressUpFrame)
        DressUpModel:SetUnit("player")
        c.n = 0
        DressUpModel:HookScript("OnDressModel", function() c.n = c.n + 1 end)
        -- A try-on needs the item in the cache, which an emptied item cache doesn't hold.
        C_Item.RequestLoadItemDataByID(35)
        return 0.5
    end,
    until_(function() return C_Item.IsItemDataCachedByID(35) end, 8, "item 35 is cached"),
    function(c)
        need("UndressSlot", type(DressUpModel.UndressSlot) == "function")
        local ti = DressUpModel:GetItemTransmogInfo(16)
        need("an info for the main hand", ti ~= nil)
        info("main hand worn", ti.appearanceID, "NoTransmogID", Constants.Transmog.NoTransmogID)
        DressUpModel:TryOn(35)
        check_eq("a try-on fills its slot", DressUpModel:GetItemTransmogInfo(16).appearanceID, 35)
        check("OnDressModel ran", c.n > 0, c.n)
        c.n = 0
        DressUpModel:UndressSlot(16)
        check_eq("undressed", DressUpModel:GetItemTransmogInfo(16).appearanceID, 0)
        check("OnDressModel ran again", c.n > 0, c.n)
        HideUIPanel(DressUpFrame)
    end,
})

test("entering combat fires PLAYER_IN_COMBAT_CHANGED(true), leaving it (false)", {
    function() listen("PLAYER_IN_COMBAT_CHANGED", "PLAYER_REGEN_DISABLED") end,
    target_mob(),
    hold_mob(true),
    mark(),
    function() CastSpellByName("Fire Blast") end,
    expect("on", "PLAYER_IN_COMBAT_CHANGED", function(a) return a[1] == true end, 6),
    function(c)
        need("in combat: true", c.on ~= nil, events_since(c.t, "PLAYER_REGEN_DISABLED"))
        c.t2 = GetTime()
        -- Fire Blast may have killed the mob already; .die on no live target would kill me.
        if UnitExists("target") and not UnitIsDead("target") and not UnitIsUnit("target", "player") then
            gm(".die")
        end
    end,
    expect("off", "PLAYER_IN_COMBAT_CHANGED", function(a) return a[1] == false end, 8, "t2"),
    function(c)
        check("out of combat: false", c.off ~= nil)
        info("after the fight: dead", UnitIsDeadOrGhost("player"), "health", UnitHealth("player"))
    end,
    -- Whatever the fight left, the next file starts alive and full.
    gm_at("player", ".revive", ".modify hp " .. UnitHealthMax("player")),
    wait(1),
})
