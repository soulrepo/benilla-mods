-- GetTickTime and what reads it (SmoothStatusBar), FontString word wrap, tooltip ANCHOR_TOP.

test("GetTickTime is the frame's time, and a smoothed bar moves", {
    function(c)
        check("GetTickTime > 0", (GetTickTime() or 0) > 0, GetTickTime())
        need("SmoothStatusBarMixin", SmoothStatusBarMixin ~= nil)
        local bar = Mixin(CreateFrame("StatusBar", nil, UIParent), SmoothStatusBarMixin)
        bar:SetMinMaxValues(0, 100)
        bar:SetValue(100)
        bar:SetSmoothedValue(20)
        c.bar = bar
    end,
    wait(1),
    function(c) check("the bar reached its target", math.abs(c.bar:GetValue() - 20) < 0.5, c.bar:GetValue()) end,
})

test("SetWordWrap / CanWordWrap", { function()
    local f = CreateFrame("Frame", nil, UIParent)
    local s = f:CreateFontString(nil, "OVERLAY", "GameFontNormal")
    check_eq("wraps by default", s:CanWordWrap(), 1)
    s:SetWordWrap(false)
    check_eq("off", s:CanWordWrap(), nil)
    s:SetWordWrap()
    check_eq("no argument turns it on", s:CanWordWrap(), 1)
end })

test("GameTooltip ANCHOR_TOP", { function()
    GameTooltip:SetOwner(UIParent, "ANCHOR_TOP")
    check_eq("GetAnchorType", GameTooltip:GetAnchorType(), "ANCHOR_TOP")
    GameTooltip:Hide()
end })
