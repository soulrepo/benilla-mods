-- ClassicAPI's widget drawing: the bar fill (statusbar/Fill.cpp), clipping and alpha gradients,
-- the mouse's halves, position animations, tiling and the clamp insets. `WOW_EXTRACT_VERIFY=1`
-- also checks every changed frame's draw against a full one.

local function near(label, got, want, by)
    check(label, got and math.abs(got - want) < (by or 0.6), { got, want })
end

local function bar()
    local b = CreateFrame("StatusBar", nil, UIParent)
    b:SetPoint("CENTER", UIParent, "CENTER", 0, 0)
    b:SetWidth(200) b:SetHeight(20)
    b:SetStatusBarTexture("Interface\\TargetingFrame\\UI-StatusBar")
    b:SetMinMaxValues(0, 100) b:SetValue(25)
    return b
end

test("a spark rides the bar's fill", {
    function(c)
        c.b = bar()
        c.spark = c.b:CreateTexture(nil, "OVERLAY")
        c.spark:SetTexture("Interface\\CastingBar\\UI-CastingBar-Spark")
        c.spark:SetWidth(10) c.spark:SetHeight(20)
        c.spark:SetPoint("LEFT", c.b:GetStatusBarTexture(), "RIGHT", 0, 0)
        return 0.1
    end,
    function(c) near("at a quarter", c.spark:GetLeft() - c.b:GetLeft(), 50) c.b:SetValue(80) return 0.1 end,
    function(c) near("at 80%", c.spark:GetLeft() - c.b:GetLeft(), 160) c.b:SetReverseFill(true) return 0.1 end,
    function(c)
        near("reversed: from the right", c.b:GetStatusBarTexture():GetLeft() - c.b:GetLeft(), 40)
        c.b:SetReverseFill(false) c.b:SetOrientation("VERTICAL") c.b:SetValue(50)
        return 0.1
    end,
    function(c) near("vertical: from the bottom", c.b:GetStatusBarTexture():GetTop() - c.b:GetBottom(), 10) c.b:Hide() end,
})

test("the player frame's health bar draws its value", {
    function() return 0.2 end,
    function()
        local b = PlayerFrameHealthBar
        local lo, hi = b:GetMinMaxValues()
        local t = b:GetStatusBarTexture()
        near("the fill is the value's share", (t:GetRight() - t:GetLeft()) / b:GetWidth(), b:GetValue() / hi, 0.02)
    end,
})

test("a scale animation ends where it began, a colour loop runs", {
    function(c)
        c.f = CreateFrame("Frame", nil, UIParent)
        c.f:SetPoint("CENTER", UIParent, "CENTER", 0, 0)
        c.f:SetWidth(40) c.f:SetHeight(40)
        c.t = c.f:CreateTexture(nil, "ARTWORK")
        c.t:SetTexture("Interface\\Icons\\INV_Misc_QuestionMark")
        c.t:SetAllPoints(c.f)
        c.done = 0
        return 0.3
    end,
    function(c)
        c.width, c.left, c.right = c.t:GetWidth(), c.t:GetLeft(), c.t:GetRight()
        info("before the animation: GetWidth", c.width, "edges", c.right - c.left)
        c.g = c.t:CreateAnimationGroup()
        local a = c.g:CreateAnimation("Scale")
        a:SetDuration(0.3) a:SetScale(1.5, 1.5)
        c.g:SetScript("OnFinished", function() c.done = c.done + 1 end)
        c.g:Play()
        c.loop = c.t:CreateAnimationGroup()
        local v = c.loop:CreateAnimation("VertexColor")
        v:SetDuration(0.2)
        v:SetStartColor(CreateColor(1, 0, 0, 1)) v:SetEndColor(CreateColor(0, 1, 0, 1))
        c.loop:SetLooping("REPEAT")
        c.loop:Play()
    end,
    until_(function(c) return c.done > 0 end, 3, "the scale finishes"),
    function(c)
        check_eq("GetWidth is as before", c.t:GetWidth(), c.width)
        near("the rect never moved", c.t:GetRight() - c.t:GetLeft(), 40)
        check_eq("nor its left edge", c.t:GetLeft(), c.left)
        check("the loop still plays", c.loop:IsPlaying())
        c.loop:Stop()
        c.f:Hide()
    end,
})

test("clip, gradient, tiles and clicks read back", { function()
    local f = CreateFrame("Button", nil, UIParent)
    f:SetPoint("CENTER", UIParent, "CENTER", 0, 0)
    f:SetWidth(100) f:SetHeight(30)
    f:SetClipsChildren(true)
    check("clips", f:DoesClipChildren())
    f:SetAlphaGradient(0, { x = 20, y = 0 })
    local t = f:CreateTexture(nil, "ARTWORK")
    t:SetTexture("Interface\\Icons\\INV_Misc_QuestionMark")
    t:SetAllPoints(f)
    t:SetHorizTile(true)
    check("tiles", t:GetHorizTile() and not t:GetVertTile())
    f:EnableMouse(true)
    f:SetMouseClickEnabled(false)
    check("motion without clicks", f:IsMouseMotionEnabled() and not f:IsMouseClickEnabled())
    f:EnableMouse(true)
    check("EnableMouse gives both back", f:IsMouseClickEnabled())
    f:SetPassThroughButtons("LeftButton", "RightButton")
end, function() return 0.3 end })

test("the clamp insets hold a frame off the screen's edge", {
    function(c)
        c.f = CreateFrame("Frame", nil, UIParent)
        c.f:SetWidth(50) c.f:SetHeight(50)
        c.f:SetPoint("TOP", UIParent, "TOP", 0, 30)
        c.f:SetClampedToScreen(true)
        c.f:SetClampRectInsets(0, 0, 16, 0)
        return 0.1
    end,
    function(c) near("16 units below the top", c.f:GetTop(), UIParent:GetTop() - 16) end,
})
