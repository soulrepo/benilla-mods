-- Later clients' widget methods, part 3 (ui/lua/widgets3.lua).

local function near(what, got, want) check(what, got and math.abs(got - want) < 0.01, { got, want }) end

test("a frame draws at its own alpha times its parent's", {
    function()
        local p = CreateFrame("Frame", nil, UIParent)
        local c = CreateFrame("Frame", nil, p)
        c:SetAlpha(0.5)
        p:SetAlpha(0.5)
        near("the child keeps its own", c:GetAlpha(), 0.5)
        near("and draws at both", c:GetEffectiveAlpha(), 0.25)
        c:SetIgnoreParentAlpha(true)
        check_eq("ignoring", c:IsIgnoringParentAlpha(), true)
        near("then at its own", c:GetEffectiveAlpha(), 0.5)
        c:SetIgnoreParentAlpha(false)
        near("and at both again", c:GetEffectiveAlpha(), 0.25)
        local d = CreateFrame("Frame", nil, p)
        near("a new child starts under its parent's", d:GetEffectiveAlpha(), 0.5)
        near("with its own whole", d:GetAlpha(), 1)
        d:SetParent(UIParent)
        near("and leaves it with the parent", d:GetEffectiveAlpha(), UIParent:GetEffectiveAlpha())
        local t = c:CreateTexture()
        check_eq("a texture does not ignore", t:IsIgnoringParentAlpha(), false)
        t:SetIgnoreParentAlpha(true)
        check_eq("until told", t:IsIgnoringParentAlpha(), true)
        check("a usage error", not pcall(t.SetIgnoreParentAlpha, t, "x"))
    end,
})

test("parent keys and debug names", {
    function()
        local p = CreateFrame("Frame", "ClassicAPITestParent", UIParent)
        local c = CreateFrame("Frame", nil, p)
        check_eq("no key yet", c:GetParentKey(), nil)
        check("an address for a name", string.find(c:GetDebugName(), "^ClassicAPITestParent%.%x+$"), c:GetDebugName())
        c:SetParentKey("child")
        check_eq("the key", c:GetParentKey(), "child")
        check("on the parent", p.child == c)
        check_eq("in the name", c:GetDebugName(), "ClassicAPITestParent.child")
        c:SetParentKey("Child")
        check_eq("a capital goes first", c:GetParentKey(), "Child")
        c:SetParentKey("other", true)
        check("the others are cleared", p.child == nil and p.Child == nil and p.other == c)
        local t = c:CreateTexture()
        t:SetParentKey("Icon")
        check_eq("a texture's", t:GetDebugName(), "ClassicAPITestParent.other.Icon")
        c:ClearParentKey()
        check_eq("gone", c:GetParentKey(), nil)
        check_eq("a named frame's own name", p:GetDebugName(), "ClassicAPITestParent")
    end,
})

test("the events a frame hears", {
    function()
        local f = CreateFrame("Frame")
        local on, units = f:IsEventRegistered("UNIT_HEALTH")
        check("not yet", on == false and units == nil)
        f:RegisterEvent("UNIT_HEALTH")
        check_eq("registered", f:IsEventRegistered("UNIT_HEALTH"), true)
        f:RegisterUnitEvent("UNIT_MANA", "player", "target")
        local a, b, c = f:IsEventRegistered("UNIT_MANA")
        check("with its units", a == true and b == "player" and c == "target", { a, b, c })
        f:UnregisterEvent("UNIT_MANA")
        check_eq("and off", f:IsEventRegistered("UNIT_MANA"), false)
    end,
})

test("flags: keys passed on, links, the highlight lock, a slider's drag", {
    function()
        local f = CreateFrame("Frame")
        check_eq("keys stay", f:GetPropagateKeyboardInput(), false)
        f:SetPropagateKeyboardInput(true)
        check_eq("keys go on", f:GetPropagateKeyboardInput(), true)
        local s = CreateFrame("ScrollingMessageFrame")
        check_eq("links on", s:GetHyperlinksEnabled(), true)
        s:SetHyperlinksEnabled(false)
        check_eq("links off", s:GetHyperlinksEnabled(), false)
        local b = CreateFrame("Button")
        check_eq("unlocked", b:IsHighlightLocked(), false)
        b:LockHighlight()
        check_eq("locked", b:IsHighlightLocked(), true)
        b:SetHighlightLocked(false)
        check_eq("unlocked again", b:IsHighlightLocked(), false)
        check_eq("no drag", CreateFrame("Slider"):IsDraggingThumb(), false)
    end,
})

test("an edit box: read only, and its highlight's colour", {
    function()
        local e = CreateFrame("EditBox", nil, UIParent)
        e:SetFontObject(ChatFontNormal) e:SetAutoFocus(false)
        check_eq("writable", e:IsReadOnly(), false)
        e:SetReadOnly(true)
        check_eq("read only", e:IsReadOnly(), true)
        e:SetText("kept")
        check_eq("a script still writes", e:GetText(), "kept")
        e:SetHighlightColor(1, 0.5, 0, 0.25)
        local r, g, b, a = e:GetHighlightColor()
        near("red", r, 1) near("green", g, 0.5) near("blue", b, 0) near("alpha", a, 0.25)
        e:Hide()
    end,
})

test("a scrolling frame: messages removed, the insert mode, the refresh callback", {
    function(c)
        local s = CreateFrame("ScrollingMessageFrame", nil, UIParent)
        c.s = s
        s:SetPoint("CENTER", UIParent, "CENTER", 0, 0) s:SetWidth(200) s:SetHeight(100)
        s:SetFontObject(ChatFontNormal) s:SetMaxLines(10)
        c.calls = 0
        s:AddOnDisplayRefreshedCallback(function(f) if f == s then c.calls = c.calls + 1 end end)
        for i = 1, 6 do s:AddMessage("line " .. i, 1, 1, 1) end
        return 0.2
    end,
    function(c)
        check_eq("one call for all six", c.calls, 1)
        c.s:RemoveMessagesByPredicate(function(text) return text == "line 2" or text == "line 6" end)
        check_eq("four left", c.s:GetNumMessages(), 4)
        check_eq("in order", c.s:GetMessageInfo(2), "line 3")
        check_eq("the newest", c.s:GetMessageInfo(4), "line 5")
        check_eq("from the bottom", c.s:GetInsertMode(), 2)
        c.s:SetInsertMode(1)
        check_eq("from the top", c.s:GetInsertMode(), 1)
        check("a usage error", not pcall(c.s.SetInsertMode, c.s, 3))
        c.s:Hide()
    end,
})

test("a bar eases to its value and follows a timer", {
    function(c)
        local b = CreateFrame("StatusBar", nil, UIParent)
        c.b = b
        b:SetPoint("CENTER", UIParent, "CENTER", 0, 0) b:SetWidth(200) b:SetHeight(20)
        b:SetStatusBarTexture("Interface\\TargetingFrame\\UI-StatusBar")
        b:SetMinMaxValues(0, 100) b:SetValue(0)
        return 0.1
    end,
    function(c)
        c.b:SetValue(100, 1)
        check_eq("easing", c.b:IsInterpolating(), true)
        check("not there yet", c.b:GetInterpolatedValue() < 50, c.b:GetInterpolatedValue())
        check_eq("the value is", c.b:GetValue(), 100)
        return 1
    end,
    function(c)
        check_eq("there", c.b:IsInterpolating(), false)
        near("whole", c.b:GetInterpolatedValue(), 100)
        c.b:SetValue(0, 1) c.b:SetToTargetValue()
        check_eq("at once", c.b:IsInterpolating(), false)
        local d = C_DurationUtil.CreateDuration()
        d:SetTimeFromStart(GetTime() - 5, 10)
        c.b:SetTimerDuration(d, 0, 1)
        check("its timer", c.b:GetTimerDuration() == d)
        return 0.1
    end,
    function(c)
        local t = c.b:GetStatusBarTexture()
        near("half left", math.floor((t:GetRight() - t:GetLeft()) / 20 + 0.5), 5)
        c.b:Hide()
    end,
})

test("slider pages and tooltip methods", {
    function()
        local s = CreateFrame("Slider")
        check_eq("obeys its step", s:GetObeyStepOnDrag(), true)
        s:SetStepsPerPage(3)
        check_eq("three a page", s:GetStepsPerPage(), 3)
        local t = CreateFrame("GameTooltip", "ClassicAPITestTip", nil, "GameTooltipTemplate")
        t:SetOwner(UIParent, "ANCHOR_NONE")
        t:SetMinimumWidth(120)
        near("the least width", t:GetMinimumWidth(), 120)
        t:SetText("Above")
        t:AddSpellByID(133)
        check("a spell under it", t:NumLines() > 2, t:NumLines())
        check_eq("its name", ClassicAPITestTipTextLeft2:GetText(), "Fireball")
        t:Hide()
    end,
})

test("a unit event by GUID, and an object's source", {
    function(c)
        local f = CreateFrame("Frame")
        c.f, c.got = f, {}
        local guid = UnitGUID("player")
        check_eq("registered", f:RegisterGUIDEvent("UNIT_HEALTH", guid), true)
        check_eq("again changes nothing", f:RegisterGUIDEvent("UNIT_HEALTH", guid), false)
        local on, back = f:IsGUIDEventRegistered("UNIT_HEALTH")
        check_eq("is", on, true) check_eq("for", back, guid)
        f:SetScript("OnEvent", function(self, event, who) table.insert(c.got, event .. " " .. tostring(who)) end)
        c.guid = guid
        gm(".modify hp 50 100")
        return 1
    end,
    function(c)
        gm(".modify hp 90 100")
        return 1
    end,
    function(c)
        check("heard", c.got[1] == "UNIT_HEALTH " .. c.guid, c.got[1])
        check("once a change", table.getn(c.got) <= 4, table.getn(c.got))
        c.f:UnregisterGUIDEvent("UNIT_HEALTH")
        check_eq("off", c.f:IsGUIDEventRegistered("UNIT_HEALTH"), false)
        local at = PlayerFrame:GetSourceLocation()
        check("made in its XML", at and string.find(at, "PlayerFrame.xml:%d+"), at)
        at = PlayerFrameHealthBar:GetSourceLocation()
        check("its bar too", at and string.find(at, "PlayerFrame.xml:%d+"), at)
        gm(".modify hp 100 100")
    end,
})

test("the unit events a GUID takes, and a unit no token names", {
    function(c)
        local f = CreateFrame("Frame")
        c.f, c.got = f, {}
        local guid, far = UnitGUID("player"), "0xF130000001000001"
        for _, name in ipairs({ "UNIT_DISPLAYPOWER", "UNIT_HEALTH", "UNIT_MAXHEALTH", "UNIT_PORTRAIT_UPDATE",
            "UNIT_MODEL_CHANGED", "UNIT_FACTION", "UNIT_FLAGS", "INCOMING_RESURRECT_CHANGED", "UNIT_AURA",
            "UNIT_MANA", "UNIT_MAXMANA", "UNIT_RAGE", "UNIT_MAXRAGE", "UNIT_ENERGY", "UNIT_MAXENERGY",
            "UNIT_FOCUS", "UNIT_COMBAT", "UNIT_IN_RANGE_UPDATE", "UNIT_VISIBILITY_CHANGED", "UNIT_TARGET" }) do
            local ok, err = pcall(f.RegisterGUIDEvent, f, name, far)
            check(name, ok, err)
        end
        local ok, err = pcall(f.RegisterGUIDEvent, f, "PLAYER_ENTERING_WORLD", guid)
        check("no unit event", not ok and string.find(err, "unknown event"), err)
        f:SetScript("OnEvent", function(self, event, who, a) table.insert(c.got, event .. " " .. who .. " " .. tostring(a)) end)
        __classicapi_guid_fire("INCOMING_RESURRECT_CHANGED", far)
        __classicapi_guid_fire("UNIT_COMBAT", far, "WOUND")
        __classicapi_guid_fire("UNIT_COMBAT", far, "WOUND")
        check_eq("each fire heard once", table.getn(c.got), 3)
        check_eq("with its argument", c.got[2], "UNIT_COMBAT " .. far .. " WOUND")
        f:UnregisterAllEvents()
        __classicapi_guid_fire("UNIT_COMBAT", far)
        check_eq("dropped", table.getn(c.got), 3)
    end,
})
