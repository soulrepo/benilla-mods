-- Lines, masks, nine slices, radial progress and moved corners.

test("shaped textures", {
    function(c)
        local f = CreateFrame("Frame", "ShapeTest", UIParent)
        c.f = f
        f:SetFrameStrata("TOOLTIP")
        f:SetWidth(600) f:SetHeight(200) f:SetPoint("CENTER", 0, 0)
        local bg = f:CreateTexture(nil, "BACKGROUND")
        bg:SetAllPoints(f) bg:SetTexture(0, 0, 0, 1)
        local function icon(i)
            local t = f:CreateTexture(nil, "ARTWORK")
            t:SetWidth(80) t:SetHeight(80)
            t:SetPoint("TOPLEFT", 10 + (i - 1) * 95, -10)
            t:SetTexture("Interface\\Icons\\Spell_Frost_FrostBolt02")
            return t
        end
        -- Radial: half a turn from the top, then feathered.
        local r = icon(1)
        r:SetRadialProgressBarPercent(0.4)
        check_eq("percent", r:GetRadialProgressBarPercent() > 0.39, true)
        r:SetRadialProgressBarStartOffset(0.5)
        r:SetRadialProgressBarFeather(0.5)
        r:SetRadialProgressBarReverse(false)
        -- A file mask.
        local m = icon(2)
        m:SetMask("Interface\\CharacterFrame\\TempPortraitAlphaMask")
        -- Two mask textures, one turned.
        local two = icon(3)
        for i = 1, 2 do
            local mask = f:CreateMaskTexture()
            check_eq("kind", mask:GetObjectType(), "MaskTexture")
            check_eq("no list of its own", mask.AddMaskTexture, nil)
            mask:SetTexture("Interface\\CharacterFrame\\TempPortraitAlphaMask")
            mask:SetWidth(80) mask:SetHeight(80)
            mask:SetPoint("CENTER", two, "CENTER", i == 1 and -20 or 20, 0)
            two:AddMaskTexture(mask)
        end
        check_eq("masks", two:GetNumMaskTextures(), 2)
        check("bad mask", not pcall(two.AddMaskTexture, two, r))
        -- Slices.
        local s = icon(4)
        s:SetWidth(170)
        s:SetTexture("Interface\\Tooltips\\UI-Tooltip-Background")
        s:SetTexture("Interface\\Buttons\\UI-Quickslot2")
        s:SetTextureSliceMargins(20, 20, 20, 20)
        check_eq("mode", s:GetTextureSliceMode(), 0)
        -- Corners.
        local v = icon(6)
        v:SetVertexOffset(UPPER_LEFT_VERTEX, 30, 0)
        -- Lines, one backwards.
        local a = f:CreateLine(nil, "OVERLAY")
        check_eq("line", a:GetObjectType(), "Line")
        check_eq("is a texture too", a:IsObjectType("Texture") and true, true)
        a:SetTexture(1, 0, 0, 1)
        a:SetThickness(6)
        a:SetStartPoint("BOTTOMLEFT", f, 20, 20)
        a:SetEndPoint("BOTTOM", f, 0, 90)
        local b = f:CreateLine(nil, "OVERLAY")
        b:SetTexture(0, 1, 0, 1)
        b:SetStartPoint("BOTTOMRIGHT", f, -20, 90)
        b:SetEndPoint("BOTTOM", f, 0, 20)
        local point, rel, x, y = b:GetStartPoint()
        check_eq("start", point, "BOTTOMRIGHT") check_eq("of", rel, f) check_eq("x", x, -20) check_eq("y", y, 90)
        local x1, y1, x2, y2 = __classicapi_line_ends(b)
        check("ends", x1 and x1 > x2 and y1 > y2, x1)
        c.b = b
        -- An atlas's coordinates are its art's.
        local at = icon(5)
        C_Texture.RegisterAtlas("shape-test", "Interface\\Icons\\Spell_Frost_FrostBolt02", 32, 32, 0.25, 0.75, 0.25, 0.75)
        at:SetAtlas("shape-test")
        at:SetTexCoord(0, 0.5, 0, 0.5)
        local _, _, _, bottom = at:GetTexCoord()
        check_eq("sprite's own", bottom, 0.5)
        at:ResetTexCoord()
        check_eq("reset", ({ at:GetTexCoord() })[8], 1)
        check_eq("still its atlas", at:GetAtlas(), "shape-test")
        at:Hide()
        -- Text: an indent, the wrapped width, the reveal.
        local text = f:CreateFontString(nil, "OVERLAY", "GameFontNormal")
        text:SetPoint("BOTTOM", 60, 10) text:SetWidth(120) text:SetJustifyH("LEFT")
        text:SetText("One two three four five six seven eight nine ten")
        check_eq("indent off", text:GetIndentedWordWrap(), nil)
        local lines = text:GetNumLines()
        text:SetIndentedWordWrap(true)
        check_eq("indent on", text:GetIndentedWordWrap(), 1)
        local w = text:GetWrappedWidth()
        check("wrapped", w > 40 and w <= 121 and text:GetStringWidth() > w, w)
        check_eq("no reveal", text:GetAlphaGradient(), -1)
        check_eq("within", text:SetAlphaGradient(4, 9), true)
        check_eq("reveal", ({ text:GetAlphaGradient() })[2], 9)
        text:ClearAlphaGradient()
        check_eq("cleared", text:GetAlphaGradient(), -1)
        check("no length", not pcall(text.SetAlphaGradient, text, 0, 0))
        local font = CreateFont("ShapeTestFont")
        font:CopyFontObject(GameFontNormal)
        font:SetIndentedWordWrap(true)
        local follows = f:CreateFontString()
        follows:SetFontObject(font)
        check_eq("from its font", follows:GetIndentedWordWrap(), 1)
        return 1
    end,
    function(c) Screenshot() return 1 end,
    function(c)
        c.b:ClearAllPoints()
        check_eq("cleared", c.b:GetStartPoint(), nil)
        c.f:Hide()
    end,
})
