-- The C functions ClassicAPI's own Lua (!!!ClassicAPI) calls, for the ones the rest of this mod
-- does not already answer. Data from capi_data.lua.

local function ns(name)
    local t = _G[name] or {}
    _G[name] = t
    return t
end

-- ── C_UIColor.GetColors: the GlobalColor.dbc table ClassicAPI embeds ─────────────────────────
ns("C_UIColor").GetColors = function()
    local out = {}
    for i, c in ipairs(__CAPI_COLORS) do
        out[i] = { baseTag = c[1], color = CreateColor(c[2] / 255, c[3] / 255, c[4] / 255, c[5] / 255) }
    end
    return out
end

-- ── Atlases: C_Texture.RegisterAtlas / GetAtlasInfo, Texture:SetAtlas ─────────────────────────
do
    local atlases = {}
    local function put(name, file, w, h, l, r, t, b, th, tv, transposed, atlasID, elementID, slice)
        atlases[string.lower(name)] = {
            elementName = name, file = file, width = w, height = h,
            leftTexCoord = l, rightTexCoord = r, topTexCoord = t, bottomTexCoord = b,
            tilesHorizontally = th and true or false, tilesVertically = tv and true or false,
            transposed = transposed, atlasID = atlasID, elementID = elementID, slice = slice,
        }
    end
    for _, a in ipairs(__CAPI_ATLASES) do put(unpack(a, 1, 14)) end
    local function named(name)
        if type(name) == "number" then name = tostring(name) end
        return type(name) == "string" and atlases[string.lower(name)] or nil
    end
    local function on(v) return v ~= nil and v ~= false end
    local T = ns("C_Texture")
    -- Atlases of an addon's own get IDs below 0; one that takes a name over keeps its IDs.
    local nextID = -1
    T.RegisterAtlas = function(name, file, w, h, l, r, t, b, th, tv)
        local function text(v) return type(v) == "string" or type(v) == "number" end
        if not text(name) or not text(file) then
            error("Usage: C_Texture.RegisterAtlas(name, file, width, height, [left, right, top, bottom, tilesHorizontally, tilesVertically])", 2)
        end
        local old = named(name)
        local atlasID, elementID = old and old.atlasID or nextID, old and old.elementID or nextID
        if not old then nextID = nextID - 1 end
        put(tostring(name), tostring(file), tonumber(w) or 0, tonumber(h) or 0, tonumber(l) or 0, tonumber(r) or 1,
            tonumber(t) or 0, tonumber(b) or 1, on(th), on(tv), false, atlasID, elementID)
        return true
    end
    T.GetAtlasInfo = function(name)
        local a = named(name)
        if not a then return nil end
        local s = a.slice
        return {
            elementName = a.elementName, filename = a.file, width = a.width, height = a.height,
            leftTexCoord = a.leftTexCoord, rightTexCoord = a.rightTexCoord,
            topTexCoord = a.topTexCoord, bottomTexCoord = a.bottomTexCoord,
            tilesHorizontally = a.tilesHorizontally, tilesVertically = a.tilesVertically,
            sliceData = s and {
                marginLeft = s[1], marginTop = s[2], marginRight = s[3], marginBottom = s[4], sliceMode = s[5],
            } or nil,
        }
    end
    T.GetAtlasExists = function(name) return named(name) ~= nil end
    T.GetAtlasID = function(name)
        local a = named(name)
        if a then return a.atlasID end
    end
    T.GetAtlasElementID = function(name)
        local a = named(name)
        if a then return a.elementID end
    end
    T.GetAtlasElements = function()
        local keys = {}
        for key in pairs(atlases) do table.insert(keys, key) end
        table.sort(keys)
        for i = 1, table.getn(keys) do keys[i] = atlases[keys[i]].elementName end
        return keys
    end
    GetAtlasInfo = GetAtlasInfo or T.GetAtlasInfo

    local host = CreateFrame("Frame")
    host:Hide()
    local tm = getmetatable(host:CreateTexture()).__index
    local stockSet, stockGet, stockTexture = tm.SetTexCoord, tm.GetTexCoord, tm.SetTexture
    local FULL = { 0, 0, 0, 1, 1, 0, 1, 1 }
    -- The atlas last set, while the texture still shows its file.
    local function live(self)
        local a = self.__atlas and atlases[string.lower(self.__atlas)]
        local file = a and self:GetTexture()
        if type(file) ~= "string" or string.lower(file) ~= string.lower(a.file) then return nil end
        return a
    end
    tm.GetAtlas = function(self) return live(self) and self.__atlas or nil end
    -- With an atlas on, a texture's coordinates are the sprite's: 0 to 1 is the whole of its art,
    -- set and read (texture/Atlas.cpp). Only such a texture has these over the stock pair.
    local function put_corners(self, c)
        if c[1] == c[3] and c[5] == c[7] and c[2] == c[6] and c[4] == c[8] then
            stockSet(self, c[1], c[5], c[2], c[4])
        else
            stockSet(self, unpack(c))
        end
    end
    local function compose(self, a, user)
        local out = {}
        for i = 1, 8, 2 do
            local x, y = user[i], user[i + 1]
            if a.transposed then x, y = y, x end
            out[i] = a.leftTexCoord + (a.rightTexCoord - a.leftTexCoord) * x
            out[i + 1] = a.topTexCoord + (a.bottomTexCoord - a.topTexCoord) * y
        end
        put_corners(self, out)
    end
    -- An atlas that goes leaves its art's file, with the coordinates the user has.
    local function drop(self)
        if live(self) then put_corners(self, self.__atlasCoords or FULL) end
        self.__atlas, self.__atlasCoords = nil, nil
    end
    local function set_coords(self, ...)
        local a, user = live(self), nil
        if a and (arg.n == 4 or arg.n == 8) then
            user = {}
            for i = 1, arg.n do
                user[i] = tonumber(arg[i])
                if not user[i] then user = nil break end
            end
        end
        if not user then return stockSet(self, unpack(arg, 1, arg.n)) end
        if arg.n == 4 then
            local l, r, t, b = unpack(user)
            user = { l, t, l, b, r, t, r, b }
        end
        self.__atlasCoords = user
        compose(self, a, user)
    end
    local function get_coords(self)
        if live(self) then return unpack(self.__atlasCoords or FULL) end
        return stockGet(self)
    end
    local function set_texture(self, ...)
        if self.__atlas then drop(self) end
        return stockTexture(self, unpack(arg, 1, arg.n))
    end
    -- The coordinates a texture keeps through SetAtlas: the user's, a tiling axis's whole.
    local function kept(self)
        if live(self) then return self.__atlasCoords or FULL end
        local c = { stockGet(self) }
        if table.getn(c) ~= 8 then return FULL end
        for i = 1, 8, 2 do
            if self.__horizTile and c[i] ~= 0 then c[i] = 1 end
            if self.__vertTile and c[i + 1] ~= 0 then c[i + 1] = 1 end
        end
        return c
    end
    -- SetAtlas(atlas [, useAtlasSize, filterMode, resetTexCoords]): no name, or one no atlas has,
    -- takes the atlas off.
    tm.SetAtlas = function(self, name, useAtlasSize, _, resetTexCoords)
        local a = named(name)
        if not a then
            drop(self)
            return
        end
        local user = on(resetTexCoords) and FULL or kept(self)
        self.__atlas = nil
        -- The tiling set before is the atlas's own now, on an axis it spans whole.
        self:SetHorizTile(a.tilesHorizontally and a.leftTexCoord == 0 and a.rightTexCoord == 1)
        self:SetVertTile(a.tilesVertically and a.topTexCoord == 0 and a.bottomTexCoord == 1)
        stockTexture(self, a.file)
        self.__atlas, self.__atlasCoords = a.elementName, user
        if not rawget(self, "SetTexCoord") then
            rawset(self, "SetTexCoord", set_coords)
            rawset(self, "GetTexCoord", get_coords)
            rawset(self, "SetTexture", set_texture)
        end
        __classicapi_atlas(self, a.leftTexCoord, a.rightTexCoord, a.topTexCoord, a.bottomTexCoord)
        compose(self, a, user)
        self:SetHorizTile(self.__horizTile)
        self:SetVertTile(self.__vertTile)
        if on(useAtlasSize) and self.SetWidth and a.width > 0 and a.height > 0 then
            self:SetWidth(a.width)
            self:SetHeight(a.height)
        end
        __classicapi_slice_atlas(self, a.slice)
    end
    tm.ResetTexCoord = function(self)
        local a = live(self)
        if a then
            self.__atlasCoords = FULL
            compose(self, a, FULL)
        else
            stockSet(self, 0, 1, 0, 1)
        end
    end
    -- SetHorizTile / SetVertTile (texture/Tile.cpp): the image repeats at its own size along the
    -- axis, one unit to a texel; an atlas's at the atlas's size, where it can repeat at all.
    local function settle_tiles(self)
        local a = self.__atlas and atlases[string.lower(self.__atlas)]
        local function axis(on, spans, size)
            if not on then return 0 end
            if not a then return -1 end
            return spans and size or 0
        end
        __classicapi_tile(self,
            axis(self.__horizTile, a and a.tilesHorizontally and a.leftTexCoord == 0 and a.rightTexCoord == 1, a and a.width),
            axis(self.__vertTile, a and a.tilesVertically and a.topTexCoord == 0 and a.bottomTexCoord == 1, a and a.height))
    end
    local function on(v) return v ~= nil and v ~= false and v ~= 0 end
    tm.SetHorizTile = function(self, tiling) self.__horizTile = on(tiling) settle_tiles(self) end
    tm.GetHorizTile = function(self) return self.__horizTile or false end
    tm.SetVertTile = function(self, tiling) self.__vertTile = on(tiling) settle_tiles(self) end
    tm.GetVertTile = function(self) return self.__vertTile or false end
    -- SetRotation(angle [, cx, cy]) / GetRotation() (texture/Transform.cpp): the drawn quad, or a
    -- string's glyphs, turned counter-clockwise by radians about a pivot, each axis 0 to 1 from the
    -- left and the bottom. A pivot stays until another is given or the turn goes back to 0. The
    -- rect scripts and anchors read does not turn.
    local fm = getmetatable(host:CreateFontString()).__index
    for kind, methods in pairs({ texture = tm, fontstring = fm }) do
        local usage = "Usage: " .. kind .. ":SetRotation(angle [, cx, cy])"
        methods.SetRotation = function(self, angle, cx, cy)
            angle, cx, cy = tonumber(angle), tonumber(cx), tonumber(cy)
            if type(self) ~= "table" or not angle then error(usage, 2) end
            if cx and cy then self.__turnX, self.__turnY = cx, cy end
            __classicapi_turn(self, angle, self.__turnX or 0.5, self.__turnY or 0.5)
            self.__turn = angle
            if angle == 0 then self.__turnX, self.__turnY = nil, nil end
        end
        methods.GetRotation = function(self)
            if type(self) ~= "table" or not self.GetObjectType then error("Usage: region:GetRotation()", 2) end
            return self.__turn or 0
        end
    end
    -- PlayerModel:SetDisplayInfo(displayID) (model/DisplayInfo.cpp): the pane shows that creature
    -- display, dressed when it is a character's; no weapons, which no display names. 0 does nothing.
    local pane = CreateFrame("PlayerModel")
    pane:Hide()
    getmetatable(pane).__index.SetDisplayInfo = function(self, id)
        id = tonumber(id)
        if not id then error("Usage: SetDisplayInfo(displayID)", 2) end
        id = math.floor(id)
        if id > 0 then __classicapi_show_display(self, id) end
    end
    -- Button:Set*Atlas(atlas[, blendMode]) (frame/StateAtlas.cpp): the atlas is required; a name
    -- no atlas has changes nothing. Else the state setter takes the atlas's file, making the
    -- state texture if there is none (the highlight one with blendMode), and the atlas is set on
    -- it.
    local probe_button = CreateFrame("Button")
    probe_button:Hide()
    local bm = getmetatable(probe_button).__index
    for _, state in ipairs({ "Normal", "Pushed", "Highlight", "Disabled" }) do
        local s = state
        local usage = s == "Highlight" and "Usage: self:SetHighlightAtlas(atlas [, blendMode])"
            or "Usage: self:Set" .. s .. "Atlas(atlas)"
        bm["Set" .. s .. "Atlas"] = function(self, name, blendMode)
            if type(name) ~= "string" and type(name) ~= "number" then error(usage, 2) end
            local a = atlases[string.lower(tostring(name))]
            if not a then return end
            if s == "Highlight" then
                self:SetHighlightTexture(a.file, blendMode)
            else
                self["Set" .. s .. "Texture"](self, a.file)
            end
            local tex = self["Get" .. s .. "Texture"] and self["Get" .. s .. "Texture"](self)
            if tex then tm.SetAtlas(tex, a.elementName) end
        end
    end
    bm.SetEnabled = function(self, on) if on then self:Enable() else self:Disable() end end
    bm.RegisterForMouse = bm.RegisterForMouse or function() end
end

-- ── Frame:GetDebugName ───────────────────────────────────────────────────────────────────────
do
    local KINDS = { "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
        "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel", "GameTooltip" }
    for _, kind in ipairs(KINDS) do
        local ok, f = pcall(CreateFrame, kind)
        local m = ok and getmetatable(f) and getmetatable(f).__index
        if ok and f.Hide then f:Hide() end
        if type(m) == "table" then
            m.GetDebugName = m.GetDebugName or function(self)
                return self:GetName() or tostring(self)
            end
            m.SetEnabled = m.SetEnabled or (m.Enable and function(self, on)
                if on then self:Enable() else self:Disable() end
            end) or nil
        end
    end
end

-- ── C_CVar ───────────────────────────────────────────────────────────────────────────────────
do
    local C = ns("C_CVar")
    C.GetCVar = C.GetCVar or function(n) return GetCVar(n) end
    C.SetCVar = C.SetCVar or function(n, v) return SetCVar(n, v) end
    C.GetCVarDefault = C.GetCVarDefault or function(n) return GetCVarDefault and GetCVarDefault(n) end
    C.GetCVarBool = C.GetCVarBool or function(n)
        local ok, v = pcall(GetCVar, n)
        return ok and v ~= nil and v ~= "0" and v ~= "" or false
    end
    C.RegisterCVar = C.RegisterCVar or function(n, v) return RegisterCVar(n, v) end
    GetCVarBool = GetCVarBool or C.GetCVarBool
end

-- ── Small namespaces the embedded Lua extends ────────────────────────────────────────────────
do
    local L = ns("C_LootHistory")
    L.GetNumItems = L.GetNumItems or function() return 0 end
    L.GetItem = L.GetItem or function() return nil end
    L.GetPlayerInfo = L.GetPlayerInfo or function() return nil end
    L.Clear = L.Clear or function() end
    ns("C_GossipInfo")
end

-- ── The CVars the DLL registers (generated from its CVar::*::Register calls) ─────────────────
do
    local CVARS = {
        { "ActionButtonUseKeyDown", "0" },
        { "CameraKeepCharacterCentered", "1" },
        { "CameraReduceUnexpectedMovement", "0" },
        { "ShakeStrengthUI", "1.000000" },
        { "SoftTargetEnemy", "0" },
        { "SoftTargetEnemyArc", "2" },
        { "SoftTargetEnemyRange", "45" },
        { "SoftTargetForce", "1" },
        { "SoftTargetFriend", "0" },
        { "SoftTargetFriendArc", "2" },
        { "SoftTargetFriendRange", "45" },
        { "SoftTargetIconEnemy", "0" },
        { "SoftTargetIconFriend", "0" },
        { "SoftTargetIconGameObject", "0" },
        { "SoftTargetIconInteract", "1" },
        { "SoftTargetInteract", "0" },
        { "SoftTargetInteractArc", "0" },
        { "SoftTargetInteractRange", "10" },
        { "SoftTargetInteractRangeIsHard", "0" },
        { "SoftTargetLowPriorityIcons", "0" },
        { "SoftTargetMatchLocked", "1" },
        { "SoftTargetNameplateFriend", "0" },
        { "SoftTargetNameplateInteract", "0" },
        { "SoftTargetNameplateSize", "19" },
        { "SoftTargetTooltipDurationMs", "2000" },
        { "SoftTargetTooltipEnemy", "0" },
        { "SoftTargetTooltipFriend", "0" },
        { "SoftTargetTooltipInteract", "0" },
        { "SoftTargetTooltipLocked", "0" },
        { "SoftTargetWithLocked", "1" },
        { "SoftTargetWorldtextFarDist", "40" },
        { "SoftTargetWorldtextNearDist", "4" },
        { "SoftTargetWorldtextNearScale", "1" },
        { "SoftTargetWorldtextSize", "32" },
        { "TargetAutoEnemy", "1" },
        { "TargetAutoFriend", "0" },
        { "TargetAutoLock", "1" },
        { "TargetEnemyAttacker", "1" },
        { "TargetNearestUseNew", "0" },
        { "TargetPriorityAllowAnyOnScreen", "0" },
        { "TargetPriorityAutoTargetIgnoreWindow", "500" },
        { "TargetPriorityCombatLock", "1" },
        { "TargetPriorityCombatLockContextualRelaxation", "1" },
        { "TargetPriorityContinueFromManualTarget", "1" },
        { "TargetPriorityPvp", "1" },
        { "TargetPriorityPvpLock", "0" },
        { "addonPerformanceMsgWarning", "0" },
        { "advancedCombatLogging", "0" },
        { "classicCombatLogging", "1" },
        { "advancedCombatLoggingMovement", "0" },
        { "autoCompleteResortNamesOnRecency", "1" },
        { "autoCompleteUseContext", "1" },
        { "autoCompleteWhenEditingFromCenter", "1" },
        { "autoDismount", "0" },
        { "autoStand", "0" },
        { "autoUnshift", "0" },
        { "backpackAutosortDisabled", "0" },
        { "bankAutosortDisabled", "0" },
        { "breakUpLargeNumbers", "1" },
        { "cameraIndirectOffset", "6.000000" },
        { "cameraIndirectVisibility", "0" },
        { "cameraZSmooth", "1" },
        { "combatLogRetentionTime", "300" },
        { "countdownForCooldowns", "0" },
        { "damageMeterEnabled", "0" },
        { "damageMeterResetOnNewInstance", "0" },
        { "dontShowEquipmentSetsOnItems", "0" },
        { "expandedCursors", "0" },
        { "maxFPS", "120" },
        { "maxFPSBk", "30" },
        { "maxFPSLoading", "10" },
        { "nameplateNotSelectedAlpha", "0.5" },
        { "nameplateSelectedAlpha", "1" },
        { "nameplateShowEnemyGuardians", "1" },
        { "nameplateShowEnemyMinions", "1" },
        { "nameplateShowEnemyPets", "1" },
        { "nameplateShowEnemyTotems", "1" },
        { "nameplateShowFriendlyNpcs", "1" },
        { "nameplateShowFriendlyPlayerGuardians", "1" },
        { "nameplateShowFriendlyPlayerMinions", "1" },
        { "nameplateShowFriendlyPlayerPets", "1" },
        { "nameplateShowFriendlyPlayerTotems", "0" },
        { "nameplateShowFriendlyPlayers", "1" },
        { "nameplateUseClassColorForFriendlyPlayerUnitNames", "0" },
        { "scriptProfile", "0" },
        { "sortBagsRightToLeft", "0" },
        { "spellClampingEnable", "1" },
        { "spellClampingMinRange", "0.0f" },
        { "stopAutoAttackOnTargetChange", "0" },
        { "test_cameraDynamicPitch", "0.000000" },
        { "test_cameraDynamicPitchBaseFovPad", "0.400000" },
        { "test_cameraDynamicPitchBaseFovPadDownScale", "0.250000" },
        { "test_cameraDynamicPitchSmartPivotCutoffDist", "10.000000" },
        { "test_cameraHeadMovementDeadZone", "0.015000" },
        { "test_cameraHeadMovementFirstPersonDampRate", "20.000000" },
        { "test_cameraHeadMovementMovingDampRate", "10.000000" },
        { "test_cameraHeadMovementMovingStrength", "0.500000" },
        { "test_cameraHeadMovementRangeScale", "5.000000" },
        { "test_cameraHeadMovementStandingDampRate", "10.000000" },
        { "test_cameraHeadMovementStandingStrength", "0.300000" },
        { "test_cameraHeadMovementStrength", "0.000000" },
        { "test_cameraOverShoulder", "0.000000" },
        { "test_cameraTargetFocusEnemyEnable", "0" },
        { "test_cameraTargetFocusEnemyStrengthPitch", "0.400000" },
        { "test_cameraTargetFocusEnemyStrengthYaw", "0.500000" },
        { "test_cameraTargetFocusInteractEnable", "0" },
        { "test_cameraTargetFocusInteractStrengthPitch", "0.750000" },
        { "test_cameraTargetFocusInteractStrengthYaw", "1.000000" },
        { "useMaxFPS", "0" },
        { "useMaxFPSBk", "0" },
    }
    for _, c in ipairs(CVARS) do __classicapi_register_cvar(c[1], c[2]) end
end

-- ── The ClassicAPI table: the DLL's own copies of functions addons may replace ──────────────
ClassicAPI = ClassicAPI or {}
ClassicAPI.wipe = ClassicAPI.wipe or wipe or function(t) for k in pairs(t) do t[k] = nil end return t end
ClassicAPI.C_CVar = ClassicAPI.C_CVar or C_CVar
ClassicAPI.IsModifiedClick = ClassicAPI.IsModifiedClick or IsModifiedClick
ClassicAPI.StopMacro = ClassicAPI.StopMacro or StopMacro or function() end

-- secureexecuterange(table, func, ...): func(key, value, ...) for each entry; an error goes to
-- the error handler and the walk goes on.
secureexecuterange = secureexecuterange or function(t, f, a1, a2, a3, a4)
    for k, v in pairs(t) do
        local ok, err = pcall(f, k, v, a1, a2, a3, a4)
        if not ok and geterrorhandler then geterrorhandler()(err) end
    end
end

C_AddOns.IsAddonVersionCheckEnabled = C_AddOns.IsAddonVersionCheckEnabled or function()
    local ok, v = pcall(GetCVar, "checkAddonVersion")
    return ok and v == "1"
end
C_AddOns.SetAddonVersionCheck = C_AddOns.SetAddonVersionCheck or function(on)
    pcall(SetCVar, "checkAddonVersion", on and "1" or "0")
end

-- ── Script errors, settings, addon enable state ──────────────────────────────────────────────
GetCallstackHeight = GetCallstackHeight or function() return 1 end
GetErrorCallstackHeight = GetErrorCallstackHeight or function() return nil end
debuglocals = debuglocals or function() return "" end

do
    local S = ns("C_SettingsUtil")
    S.OpenSettingsPanel = S.OpenSettingsPanel or function(category, element)
        __classicapi_fire("SETTINGS_PANEL_OPEN", category, element)
    end
    S.NotifySettingsLoaded = S.NotifySettingsLoaded or function()
        __classicapi_fire("SETTINGS_LOADED")
    end
end

-- C_AddOns.GetAddOnEnableState(addon [, character]): 2 enabled, 0 not (1.12 keeps one list
-- per character, so there is no "some characters").
C_AddOns.GetAddOnEnableState = C_AddOns.GetAddOnEnableState or function(addon)
    local ok, _, _, _, enabled = pcall(GetAddOnInfo, addon)
    return (ok and enabled) and 2 or 0
end

Enum.AddOnEnableState = Enum.AddOnEnableState or { None = 0, Some = 1, All = 2 }

-- EditBox:SetCursorPosition / GetCursorPosition / GetUTF8CursorPosition (editbox/Methods.cpp): the
-- caret as a byte offset, and as the characters before it. Moving it drops the selection.
do
    local probe_box = CreateFrame("EditBox")
    probe_box:Hide()
    local m = getmetatable(probe_box).__index
    m.SetCursorPosition = function(self, pos)
        pos = tonumber(pos)
        if not pos then error("Usage: EditBox:SetCursorPosition(position)", 2) end
        __classicapi_caret(self, pos)
    end
    m.GetCursorPosition = function(self) return (__classicapi_caret(self)) end
    m.GetUTF8CursorPosition = function(self)
        local _, chars = __classicapi_caret(self)
        return chars
    end
end

-- region:SetToDefaults(): back to the state the class constructs (ClassicAPI frame/Defaults.cpp,
-- the part 1.12 can express): no points, no scripts, opaque, scale 1, shown; a texture with no
-- art, white and full coords; a font string with no text.
do
    local SCRIPTS = { "OnShow", "OnHide", "OnUpdate", "OnEvent", "OnEnter", "OnLeave", "OnMouseDown",
        "OnMouseUp", "OnClick", "OnSizeChanged", "OnMouseWheel", "OnDragStart", "OnDragStop" }
    local function frame_defaults(self)
        self:ClearAllPoints()
        for _, s in ipairs(SCRIPTS) do
            if self:HasScript(s) then pcall(self.SetScript, self, s, nil) end
        end
        self:SetAlpha(1)
        if self.SetScale then self:SetScale(1) end
        if self.SetFrameStrata then pcall(self.SetFrameStrata, self, "MEDIUM") end
        self:Show()
    end
    for _, kind in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
        "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel" }) do
        local ok, f = pcall(CreateFrame, kind)
        local m = ok and getmetatable(f) and getmetatable(f).__index
        if ok and f.Hide then f:Hide() end
        if type(m) == "table" and not m.SetToDefaults then m.SetToDefaults = frame_defaults end
    end
    local host = CreateFrame("Frame")
    host:Hide()
    local tm = getmetatable(host:CreateTexture()).__index
    tm.SetToDefaults = tm.SetToDefaults or function(self)
        self:ClearAllPoints()
        self:SetTexture(nil)
        self:SetVertexColor(1, 1, 1, 1)
        self:SetTexCoord(0, 1, 0, 1)
        self:SetAlpha(1)
        self:Show()
    end
    local fm = getmetatable(host:CreateFontString()).__index
    fm.SetToDefaults = fm.SetToDefaults or function(self)
        self:ClearAllPoints()
        pcall(self.SetText, self, "")
        self:SetTextColor(1, 1, 1, 1)
        self:SetAlpha(1)
        self:Show()
    end
end

C_Item.DoesItemExistByID = C_Item.DoesItemExistByID or function(id)
    id = tonumber(id)
    return id ~= nil and id > 0
end

-- region:GetRect() -> left, bottom, width, height
do
    local host = CreateFrame("Frame")
    host:Hide()
    local function get_rect(self)
        local l, b = self:GetLeft(), self:GetBottom()
        if not l then return nil end
        return l, b, self:GetWidth(), self:GetHeight()
    end
    for _, o in ipairs({ host, host:CreateTexture(), host:CreateFontString(), CreateFrame("Button"),
        CreateFrame("EditBox"), CreateFrame("ScrollFrame"), CreateFrame("Slider"), CreateFrame("StatusBar"),
        CreateFrame("CheckButton") }) do
        local m = getmetatable(o).__index
        if type(m) == "table" then
            m.GetRect = m.GetRect or get_rect
            m.GetScaledRect = m.GetScaledRect or function(self)
                local l, b, w, h = get_rect(self)
                if not l then return nil end
                local s = self.GetEffectiveScale and self:GetEffectiveScale() or 1
                return l * s, b * s, w * s, h * s
            end
        end
        if o.Hide then o:Hide() end
    end
end

-- Texture:SetDesaturation(amount): 1.12's SetDesaturated takes on/off.
do
    local host = CreateFrame("Frame")
    host:Hide()
    local tm = getmetatable(host:CreateTexture()).__index
    tm.SetDesaturation = tm.SetDesaturation or function(self, v)
        if self.SetDesaturated then self:SetDesaturated((tonumber(v) or 0) > 0) end
        self.__desaturation = v
    end
    tm.GetDesaturation = tm.GetDesaturation or function(self) return self.__desaturation or 0 end
end

-- EditBox focus and enable state (1.12 has neither query): kept by the setters and the focus
-- events the engine fires.
do
    local probe = CreateFrame("EditBox")
    probe:Hide()
    local m = getmetatable(probe).__index
    local focused
    local stockSetFocus, stockClearFocus = m.SetFocus, m.ClearFocus
    m.SetFocus = function(self) focused = self; return stockSetFocus(self) end
    m.ClearFocus = function(self) if focused == self then focused = nil end; return stockClearFocus(self) end
    m.HasFocus = m.HasFocus or function(self) return focused == self end
    m.ClearHighlightText = m.ClearHighlightText or function(self) self:HighlightText(0, 0) end
    if not m.Enable then
        m.Enable = function(self) self.__disabled = nil; self:EnableMouse(true) end
        m.Disable = function(self) self.__disabled = true; self:ClearFocus(); self:EnableMouse(false) end
        m.IsEnabled = function(self) return not self.__disabled end
        m.SetEnabled = function(self, on) if on then self:Enable() else self:Disable() end end
    end
end

-- C_PlayerCache.IsEnabled / SetEnabled (remember players across sessions): kept, on.
do
    local P = ns("C_PlayerCache")
    local on = true
    P.IsEnabled = P.IsEnabled or function() return on end
    P.SetEnabled = P.SetEnabled or function(v) on = v and true or false end
end

-- C_DamageMeter is damagemeter.lua.

-- Slider: later clients' enable state and step-on-drag.
do
    local probe = CreateFrame("Slider")
    probe:Hide()
    local m = getmetatable(probe).__index
    m.SetObeyStepOnDrag = m.SetObeyStepOnDrag or function(self, on) self.__obeyStep = on end
    m.GetObeyStepOnDrag = m.GetObeyStepOnDrag or function(self) return self.__obeyStep or false end
    if not m.Enable then
        m.Enable = function(self) self.__disabled = nil; self:EnableMouse(true) end
        m.Disable = function(self) self.__disabled = true; self:EnableMouse(false) end
        m.IsEnabled = function(self) return not self.__disabled end
    end
    m.SetEnabled = m.SetEnabled or function(self, on) if on then self:Enable() else self:Disable() end end
end

-- Text-to-speech settings the Settings window shows (nothing speaks here).
for _, c in ipairs({ { "ttsSpeed", "0" }, { "ttsVoice", "0" }, { "ttsVolume", "100" },
    { "ttsVoiceAlternate", "0" } }) do
    __classicapi_register_cvar(c[1], c[2])
end

-- C_VoiceChat.GetTtsVoices: no speech here, one placeholder voice.
do
    local V = ns("C_VoiceChat")
    V.GetTtsVoices = V.GetTtsVoices or function() return { { voiceID = 0, name = "None" } } end
    V.SpeakText = V.SpeakText or function() end
    V.StopSpeakingText = V.StopSpeakingText or function() end
end

-- FontString:IsTruncated(): the text is wider (or taller) than the string's box.
do
    local host = CreateFrame("Frame")
    host:Hide()
    local fm = getmetatable(host:CreateFontString()).__index
    fm.IsTruncated = fm.IsTruncated or function(self)
        local w = self:GetWidth() or 0
        return w > 0 and (self:GetStringWidth() or 0) > w + 0.5
    end
end

-- FontString:GetStringHeight() (fontstring/Metrics.cpp): the laid-out height of the text.
do
    local host = CreateFrame("Frame")
    host:Hide()
    local fm = getmetatable(host:CreateFontString()).__index
    fm.GetStringHeight = fm.GetStringHeight or function(self)
        if type(self) ~= "table" then error("Usage: fontstring:GetStringHeight()", 2) end
        return __classicapi_string_height(self)
    end
end

-- GameTooltip:SetAnchorType(type [, x [, y]]) (tooltip/Layout.cpp): re-anchors an owned tooltip.
do
    local tt = CreateFrame("GameTooltip")
    tt:Hide()
    local m = getmetatable(tt).__index
    m.SetAnchorType = m.SetAnchorType or function(self, anchor, x, y)
        if type(anchor) ~= "string" then
            error("Usage: GameTooltip:SetAnchorType(anchorType [, Xoffset] [, Yoffset])", 2)
        end
        __classicapi_tooltip_anchor(self, anchor, tonumber(x), tonumber(y))
    end
end

-- GameTooltip:GetOwner(): the frame SetOwner named.
do
    local tt = CreateFrame("GameTooltip")
    tt:Hide()
    local m = getmetatable(tt).__index
    if not m.GetOwner then
        local stock = m.SetOwner
        m.SetOwner = function(self, owner, a, b, c)
            self.__owner = owner
            return stock(self, owner, a, b, c)
        end
        m.GetOwner = function(self) return self.__owner end
    end
end

-- Chat names coloured by class, per chat type (pfUI colours names itself; this keeps the setting).
-- SetChatColorNameByClass / GetChatColorNameByClass are chatclass.lua.

-- Macro icons: C_Macro.GetMacroIcon(slot) and the icon lists the icon picker fills.
do
    local M = ns("C_Macro")
    M.GetMacroIcon = M.GetMacroIcon or function(slot)
        local _, texture = GetMacroInfo(slot)
        return texture
    end
    local function fill(t)
        for i = 1, (GetNumMacroIcons and GetNumMacroIcons() or 0) do
            local tex = GetMacroIconInfo(i)
            if tex then table.insert(t, tex) end
        end
        return t
    end
    GetLooseMacroIcons = GetLooseMacroIcons or fill
    GetLooseMacroItemIcons = GetLooseMacroItemIcons or function(t) return t end
    GetMacroIcons = GetMacroIcons or fill
    GetMacroItemIcons = GetMacroItemIcons or function(t) return t end
end

-- ── The rest of C_AddOns, over 1.12's AddOn API ──────────────────────────────────────────────
do
    local A = C_AddOns
    local function info(a)
        local ok, name, title, notes, enabled, loadable, reason, security = pcall(GetAddOnInfo, a)
        if not ok or not name then return nil end
        return name, title, notes, enabled, loadable, reason, security
    end
    A.GetAddOnTitle = A.GetAddOnTitle or function(a) local _, t = info(a); return t end
    A.GetAddOnNotes = A.GetAddOnNotes or function(a) local _, _, n = info(a); return n end
    A.GetAddOnSecurity = A.GetAddOnSecurity or function(a) local _, _, _, _, _, _, s = info(a); return s or "INSECURE" end
    A.IsAddOnLoadable = A.IsAddOnLoadable or function(a)
        local name, _, _, _, loadable, reason = info(a)
        if not name then return false, "MISSING" end
        return loadable and true or false, reason
    end
    A.IsAddOnDefaultEnabled = A.IsAddOnDefaultEnabled or function() return true end
    A.GetAddOnInterfaceVersion = A.GetAddOnInterfaceVersion or function(a)
        local ok, v = pcall(GetAddOnMetadata, a, "Interface")
        return ok and tonumber(v) or 11200
    end
    A.DoesAddOnHaveLoadError = A.DoesAddOnHaveLoadError or function() return false end
    A.EnableAllAddOns = A.EnableAllAddOns or EnableAllAddOns or function()
        for i = 1, GetNumAddOns() do EnableAddOn(i) end
    end
    A.DisableAllAddOns = A.DisableAllAddOns or DisableAllAddOns or function()
        for i = 1, GetNumAddOns() do DisableAddOn(i) end
    end
    A.ResetAddOns = A.ResetAddOns or ResetAddOns or function() end
    A.ResetDisabledAddOns = A.ResetDisabledAddOns or ResetDisabledAddOns or function() end
    A.SaveAddOns = A.SaveAddOns or SaveAddOns or function() end
    A.GetScriptsDisallowedForBeta = A.GetScriptsDisallowedForBeta or function() return false end
    A.GetAddOnLocalTable = A.GetAddOnLocalTable or function() return nil end
    -- the later-client GetAddOnInfo: name, title, notes, loadable, reason, security, updateAvailable
    A.GetAddOnInfo = function(a)
        local name, title, notes, _, loadable, reason, security = info(a)
        if not name then return nil end
        return name, title, notes, loadable and true or false, reason, security or "INSECURE", false
    end

    local P = ns("C_AddOnProfiler")
    P.IsEnabled = P.IsEnabled or function() return false end
    P.GetAddOnMetric = P.GetAddOnMetric or function() return 0 end
    P.GetApplicationMetric = P.GetApplicationMetric or function() return 0 end
    P.GetOverallMetric = P.GetOverallMetric or function() return 0 end
    -- No per-addon script timing here, so the profiler reports itself off and every metric 0.
    P.GetTopKAddOnsForMetric = P.GetTopKAddOnsForMetric or function() return {} end
    P.GetTicksPerSecond = P.GetTicksPerSecond or function() return 1000000 end
    Enum = Enum or {}
    Enum.AddOnProfilerMetric = Enum.AddOnProfilerMetric or { SessionAverageTime = 0,
        RecentAverageTime = 1, EncounterAverageTime = 2, LastTime = 3, PeakTime = 4,
        CountTimeOver1Ms = 5, CountTimeOver5Ms = 6, CountTimeOver10Ms = 7, CountTimeOver50Ms = 8,
        CountTimeOver100Ms = 9, CountTimeOver500Ms = 10, CountTimeOver1000Ms = 11 }
end

-- C_AddOns.GetAddOnMetadata(addon, field): the TOC field; "Group" defaults to the addon this one
-- extends (a dependency whose name starts its own), else its own name, as ClassicAPI groups them.
do
    local stock = GetAddOnMetadata
    C_AddOns.GetAddOnMetadata = function(a, field)
        local ok, v = pcall(stock, a, field)
        v = ok and v or nil
        if v ~= nil or field ~= "Group" then return v end
        local name = GetAddOnInfo(a)
        if not name then return nil end
        for _, dep in ipairs({ GetAddOnDependencies(a) }) do
            if string.sub(name, 1, string.len(dep)) == dep and dep ~= name then return dep end
        end
        return name
    end
end

do
    local probe = CreateFrame("EditBox")
    probe:Hide()
    local m = getmetatable(probe).__index
    m.HasText = m.HasText or function(self) return (self:GetText() or "") ~= "" end
end

-- Dismount(): cancel the mount aura (a buff whose spell applies SPELL_AURA_MOUNTED).
Dismount = Dismount or function()
    for i = 1, 32 do
        local aura = C_UnitAuras.GetAuraDataByIndex("player", i, "HELPFUL")
        if not aura then return end
        if aura.spellId and C_Spell.IsMountSpell(aura.spellId) then
            local index = GetPlayerBuff(i - 1, "HELPFUL")
            if index and index >= 0 then CancelPlayerBuff(index) end
            return
        end
    end
end
