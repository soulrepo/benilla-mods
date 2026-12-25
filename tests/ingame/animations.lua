-- Curves, cooldown edges, the later animation kinds, control points and animation XML.
test("curves are read as ClassicAPI reads them", {
    function()
        local c = C_CurveUtil.CreateCurve()
        check_eq("empty", c:Evaluate(3), 0)
        c:AddPoint(0, 0) c:AddPoint(10, 100) c:AddPoint(5, 20)
        check_eq("count", c:GetPointCount(), 3)
        check_eq("in order", c:GetPoint(2).x, 5)
        check_eq("linear", c:Evaluate(2.5), 10)
        c:SetType(Enum.LuaCurveType.Step)
        check_eq("step", c:Evaluate(7), 20)
        c:SetType(Enum.LuaCurveType.Cosine)
        check("cosine", math.abs(c:Evaluate(7.5) - 60) < 0.001)
        c:SetPoints({ { x = 3, y = 3 }, { x = 0, y = 0 }, { x = 1, y = 1 }, { x = 2, y = 2 } })
        c:SetType(Enum.LuaCurveType.Cubic)
        check_eq("cubic starts at the second point", c:Evaluate(-5), 1)
        check("cubic", math.abs(c:Evaluate(1.5) - 1.5) < 0.001)
        local copy = c:Copy()
        c:RemovePoint(1)
        check_eq("copy", copy:GetPointCount(), 4) check_eq("removed", c:GetPointCount(), 3)
        check("no such point", not pcall(c.RemovePoint, c, 9)) check_eq("past the end", c:GetPoint(9), nil)
        check("bad type", not pcall(c.SetType, c, 4))
        c:SetToDefaults()
        check_eq("defaults", c:GetType(), 0)
        local k = C_CurveUtil.CreateColorCurve()
        k:AddPoint(0, CreateColor(0, 0, 0, 1)) k:AddPoint(1, CreateColor(1, 0, 0, 1))
        local r, g, _, a = k:EvaluateUnpacked(0.5)
        check("colour", math.abs(r - 0.5) < 0.01 and g == 0 and a == 1)
        check_eq("colour point", k:GetPoint(2).y.r, 1)
        check_eq("boolean", C_CurveUtil.EvaluateColorFromBoolean(true, CreateColor(1, 1, 1, 1), CreateColor(0, 0, 0, 0)).r, 1)
        check_eq("boolean value", C_CurveUtil.EvaluateColorValueFromBoolean(false, 1, 0), 0)
    end,
})

test("path points keep their orders", {
    function()
        local g = UIParent:CreateAnimationGroup()
        local p = g:CreateAnimation("Path")
        check_eq("none", p:GetMaxControlPointOrder(), -1)
        local a, b = p:CreateControlPoint(), p:CreateControlPoint()
        check_eq("first", a:GetOrder(), 0) check_eq("second", b:GetOrder(), 1)
        local c = p:CreateControlPoint(nil, nil, 0)
        check_eq("taken", c:GetOrder(), 0) check_eq("moved up", a:GetOrder(), 1) check_eq("moved up too", b:GetOrder(), 2)
        p:SetCurveType("SMOOTH")
        check_eq("curve", p:GetCurveType(), "SMOOTH")
        check("bad curve", not pcall(p.SetCurveType, p, "BAD"))
        p:SetParentKey("Way")
        check_eq("key", g.Way, p) check_eq("key read", p:GetParentKey(), "Way")
    end,
})

test("animation templates load", {
    function()
        local f = CreateFrame("Frame", "CapiAnimXml", UIParent, "CapiAnimFrameTemplate")
        local g = f.Fade
        check("the group's key", g)
        check_eq("type", g:GetObjectType(), "AnimationGroup")
        check_eq("looping", g:GetLooping(), "REPEAT")
        check_eq("mixin", g.Hello and g:Hello(), "hi")
        check_eq("key value", g.speed, 4)
        local a = g.Out
        check("the animation's key", a)
        check_eq("from", a:GetFromAlpha(), 1) check_eq("to", a:GetToAlpha(), 0.25)
        check_eq("duration", a:GetDuration(), 0.5) check_eq("order", a:GetOrder(), 2)
        check_eq("smoothing", a:GetSmoothing(), "IN_OUT")
        check_eq("points", g.Way:GetMaxControlPointOrder(), 1)
        local x, y = g.Way.Last:GetOffset()
        check_eq("x", x, 8) check_eq("y", y, -4)
        check_eq("OnLoad after its animations", table.concat(CapiAnimLog, " "), "out group")
        check("a texture's group", f.Icon.Pulse)
        check_eq("masked", f.Icon:GetNumMaskTextures(), 1)
        check_eq("line", f.Rule:GetObjectType(), "Line")
        check_eq("line's end", f.Rule:GetEndPoint(), "RIGHT")
        check_eq("radial bar", f.Bar:GetRadialProgressBarPercent(), 0.5)
        f:Hide()
        local made = f:CreateAnimationGroup("$parentMade", "CapiAnimGroupTemplate")
        check_eq("name", made:GetName(), "CapiAnimXmlMade") check("from a template", made.Out)
        local ok, err = pcall(f.CreateAnimationGroup, f, nil, "NoSuchThing")
        check("no template", not ok and string.find(err, "Couldn't find inherited node", 1, true))
    end,
})

test("a radial animation fills its bar", {
    function()
        local t = UIParent:CreateTexture()
        t:SetTexture("Interface\\Icons\\Spell_Nature_Regeneration")
        local g = t:CreateAnimationGroup()
        local a = g:CreateAnimation("RadialProgress")
        a:SetFromPercent(0.2) a:SetToPercent(0.8) a:SetDuration(0.2)
        check_eq("from", a:GetFromPercent(), 0.2)
        g:SetToFinalAlpha(true)
        g:Play()
        CapiRadial = t
        return 0.6
    end, function()
        check("filled: " .. tostring(CapiRadial:GetRadialProgressBarPercent()), math.abs(CapiRadial:GetRadialProgressBarPercent() - 0.8) < 0.05)
    end,
})

test("cooldowns sweep", {
    function()
        CapiCds = {}
        for i = 1, 4 do
            local b = CreateFrame("Frame", nil, UIParent)
            b:SetWidth(64) b:SetHeight(64)
            b:SetPoint("CENTER", UIParent, "CENTER", (i - 2.5) * 80, 0)
            local t = b:CreateTexture(nil, "BACKGROUND")
            t:SetAllPoints(b) t:SetTexture("Interface\\Icons\\Spell_Nature_Regeneration")
            local cd = CreateFrame("Cooldown", nil, b)
            cd:SetAllPoints(b)
            CapiCds[i] = cd
        end
        local now = GetTime()
        CapiCds[1]:SetCooldown(now - 3, 10)
        CapiCds[2]:SetReverse(true) CapiCds[2]:SetDrawEdge(true) CapiCds[2]:SetCooldown(now - 3, 10)
        CapiCds[3]:SetDrawEdge(true) CapiCds[3]:SetUseCircularEdge(true) CapiCds[3]:SetCooldown(now - 6, 10)
        CapiCds[4]:SetCooldown(now - 9.2, 10)
        check_eq("circular", CapiCds[3]:GetEdgeScale(), 1)
        CapiCds[3]:SetEdgeScale(2)
        check_eq("scale", CapiCds[3]:GetEdgeScale(), 2)
        return 1
    end, function() Screenshot() return 0.5 end, function()
        for i = 1, 4 do CapiCds[i]:GetParent():Hide() end
    end,
})
