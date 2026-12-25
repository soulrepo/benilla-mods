-- Every function, enum, constant and event the original documents is here.
test("everything documented exists", { function(c)
    local missing, n = {}, 0
    -- Not ported: the replay viewer's log reader and a debug reading of the drawn glyphs.
    local function miss(what)
        if not string.find(what, "C_CombatLogReplay", 1, true) and not string.find(what, "GetGlyphVerts", 1, true) then
            table.insert(missing, what)
        end
    end
    local WIDGETS = { GameTooltipAPI = "GameTooltip", SimpleFrameAPI = "Frame", SimpleEditBoxAPI = "EditBox",
        SimpleModelAPI = "Model", SimpleButtonAPI = "Button", SimpleSliderAPI = "Slider",
        SimpleStatusBarAPI = "StatusBar", SimpleMessageFrameAPI = "MessageFrame", SimpleHTMLAPI = "SimpleHTML",
        SimpleScrollingMessageFrameAPI = "ScrollingMessageFrame", SimplePlayerModelAPI = "PlayerModel",
        SimpleDressUpModelAPI = "DressUpModel", FrameAPICooldown = "Cooldown", FrameAPIModelSceneFrame = "ModelScene" }
    local host = CreateFrame("Frame")
    local objects = { SimpleTextureAPI = host:CreateTexture(), SimpleFontStringAPI = host:CreateFontString(),
        SimpleScriptRegionAPI = host, SimpleFontAPI = GameFontNormal, SimpleLineAPI = host:CreateLine(),
        FrameAPIModelSceneFrameActor = CreateFrame("ModelScene"):CreateActor() }
    for system, kind in pairs(WIDGETS) do objects[system] = CreateFrame(kind) end
    for _, name in ipairs(C_APIDocumentation.GetSystems()) do
        local s = C_APIDocumentation.GetSystem(name)
        for _, f in ipairs(s.Functions) do
            n = n + 1
            local where
            if s.Type == "ScriptObject" then
                where = objects[name]
            elseif s.Namespace then where = getglobal(s.Namespace)
            else where = getfenv(0) end
            local glue = f.Documentation and string.find(table.concat(f.Documentation, " "), "only on the glue", 1, true)
            if s.Environment ~= "Glue" and not glue and (not where or not where[f.Name]) then miss((s.Namespace or name) .. "." .. f.Name) end
        end
        for _, t in ipairs(s.Tables) do
            local where = t.Type == "Enumeration" and Enum or t.Type == "Constants" and Constants
            for _, f in ipairs(where and (t.Fields or t.Values) or {}) do
                n = n + 1
                local have = where[t.Name] and where[t.Name][f.Name]
                if have ~= (f.EnumValue or f.Value) then miss(t.Name .. "." .. f.Name .. "=" .. tostring(have)) end
            end
        end
        for _, e in ipairs(s.Events) do
            n = n + 1
            if not pcall(host.RegisterEvent, host, e.LiteralName) then miss("event " .. e.LiteralName) end
        end
    end
    for i = 1, table.getn(missing), 12 do
        local line = {}
        for j = i, math.min(i + 11, table.getn(missing)) do table.insert(line, missing[j]) end
        check("missing " .. i, false, table.concat(line, " "))
    end
    check("counted", n > 1500, n)
end })

test("portrait clip and drawn corners", { function(c)
    local f = CreateFrame("PlayerModel", "RoundPane", UIParent)
    f:SetPoint("CENTER", -120, 0) f:SetWidth(200) f:SetHeight(200)
    f:SetUnit("player")
    check_eq("clip on", f:SetPortraitClip(true), true)
    local g = CreateFrame("Model", "RoundFile", UIParent)
    g:SetPoint("CENTER", 120, 0) g:SetWidth(200) g:SetHeight(200)
    g:SetModel("Creature\\Wolf\\Wolf.mdx")
    check_eq("clip on a file", g:SetPortraitClip(1), true)
    local t = f:CreateTexture(nil, "BACKGROUND") t:SetAllPoints(f) t:SetTexture(0.4, 0, 0)
    local u = g:CreateTexture(nil, "BACKGROUND") u:SetAllPoints(g) u:SetTexture(0, 0.3, 0)
    local x1, y1, x2, y2, x3, y3, x4, y4, b, l, tp, r = t:GetCorners()
    check("corners", x1 == l and y1 == tp and x4 == r and y4 == b and r > l and tp > b and r < 1, x1)
    return 6
end, function(c)
    check_eq("clip off", RoundPane:SetPortraitClip(false), false)
    check_eq("strings", C_StringUtil.WrapString("a", "<", ">") .. C_StringUtil.RoundToNearestString(2.5), "<a>3")
    check_eq("font height", (function() local h = GameFontNormal:GetFontHeight() return h > 0 end)(), true)
    RoundPane:Hide() RoundFile:Hide()
end })

test("settings and stand-in addons", { function(c)
    check_eq("follow", GetCVar("CameraFollowPitchOffset"), "15.000000")
    check_eq("warning mode", GetCVar("frameScriptFunctionInheritanceWarningMode"), "0")
    for _, n in ipairs({ "Blizzard_MicroMenu", "Blizzard_SharedXML", "Blizzard_StaticPopup" }) do
        check(n, C_AddOns.DoesAddOnExist(n), tostring(GetAddOnInfo(n)))
    end
end })
