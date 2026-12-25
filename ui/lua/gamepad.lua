-- Text to speech (voicechat/Tts.cpp), the gamepad functions (gamepad/*.cpp) and
-- SetPreferredGamepadInteractTarget (target/GamepadInteract.cpp).
--
-- No gamepad is read here, so every answer is the one the DLL gives with none connected: the
-- configs, names, settings and frame switches work, and no button or stick ever arrives.
local function ns(name)
    local t = getglobal(name)
    if type(t) ~= "table" then t = {} setglobal(name, t) end
    return t
end
local function usage(text) error("Usage: " .. text, 3) end
local function int(v) return v >= 0 and math.floor(v) or math.ceil(v) end
local function cvarNumber(name, default) return tonumber(GetCVar(name) or "") or default end

-- ---- Text to speech ------------------------------------------------------------------------------
do
    local V, T = ns("C_VoiceChat"), ns("C_TTSSettings")
    local known
    local function same(a, b)
        if table.getn(a) ~= table.getn(b) then return false end
        for i = 1, table.getn(a) do if a[i][2] ~= b[i][2] then return false end end
        return true
    end
    local function refresh()
        local before = known or {}
        known = __classicapi_tts_voices()
        if not same(before, known) then __classicapi_fire("VOICE_CHAT_TTS_VOICES_UPDATE") end
        return known
    end
    -- The list is a program's answer, so the settings read the last one.
    local function voices() return known or refresh() end
    local function list()
        local out = {}
        for i, v in ipairs(refresh()) do out[i] = { voiceID = i - 1, name = v[2] } end
        return out
    end
    V.GetTtsVoices = function() return list() end
    V.GetRemoteTtsVoices = function() return list() end

    local driver = CreateFrame("Frame")
    driver:Hide()
    local NAMES = { STARTED = "VOICE_CHAT_TTS_PLAYBACK_STARTED", FINISHED = "VOICE_CHAT_TTS_PLAYBACK_FINISHED" }
    local function failed(status, id, dest)
        __classicapi_fire("VOICE_CHAT_TTS_PLAYBACK_FAILED", status, id, dest)
    end
    driver:SetScript("OnUpdate", function()
        local events, busy = __classicapi_tts_poll()
        if not busy then driver:Hide() end
        for _, e in ipairs(events or {}) do
            if e[1] == "STARTED" then __classicapi_fire(NAMES.STARTED, 1, e[2], 0, e[3])
            elseif e[1] == "FINISHED" then __classicapi_fire(NAMES.FINISHED, 1, e[2], e[3])
            else failed("InternalError", e[2], e[3]) end
        end
    end)
    driver:Show() -- once, for speech from before a reload

    local nextID = 0
    local function opt(v, default) return tonumber(v) and int(tonumber(v)) or default end
    V.SpeakText = function(voiceID, text, destination, rate, volume)
        if not tonumber(voiceID) or (type(text) ~= "string" and type(text) ~= "number") then
            usage("C_VoiceChat.SpeakText(voiceID, text [, destination, rate, volume])")
        end
        nextID = nextID + 1
        local dest = opt(destination, 1) == 4 and 4 or 1
        local all = voices()
        if table.getn(all) == 0 then return failed("EngineAllocationFailed", nextID, dest) end
        local voice = all[int(tonumber(voiceID)) + 1]
        if not voice then return failed("InternalError", nextID, dest) end
        local r = math.max(-10, math.min(10, opt(rate, 0)))
        local v = math.max(0, math.min(100, opt(volume, 100)))
        __classicapi_tts_speak(nextID, dest, voice[1], tostring(text), r, v)
        driver:Show()
    end
    V.StopSpeakingText = function() __classicapi_tts_stop() end

    local function setting(cvar, default, low, high)
        local function clamp(v) return math.max(low, math.min(high(), int(v))) end
        return function() return clamp(cvarNumber(cvar, default)) end,
            function(v) if tonumber(v) then SetCVar(cvar, tostring(clamp(tonumber(v)))) end end
    end
    T.GetSpeechRate, T.SetSpeechRate = setting("ttsSpeed", 0, -10, function() return 10 end)
    T.GetSpeechVolume, T.SetSpeechVolume = setting("ttsVolume", 100, 0, function() return 100 end)
    T.GetSpeechVoiceID, T.SetVoiceOption =
        setting("ttsVoice", 0, 0, function() return math.max(0, table.getn(voices()) - 1) end)
    T.GetVoiceOptionName = function()
        local v = voices()[T.GetSpeechVoiceID() + 1]
        return v and v[2] or ""
    end
    T.SetVoiceOptionByName = function(name)
        if type(name) ~= "string" then return end
        for i, v in ipairs(voices()) do
            if string.lower(v[2]) == string.lower(name) then return T.SetVoiceOption(i - 1) end
        end
    end
    T.SetDefaultSettings = function()
        T.SetVoiceOption(table.getn(voices()) > 1 and 1 or 0)
        T.SetSpeechRate(0)
        T.SetSpeechVolume(100)
        __classicapi_fire("VOICE_CHAT_TTS_VOICES_UPDATE")
    end
    T.RefreshVoices = function() refresh() end
end

-- ---- Gamepad: settings ---------------------------------------------------------------------------
for _, c in ipairs({
    { "GamePadEnable", "0" }, { "GamePadSingleActiveID", "0" }, { "GamePadStickAxisButtons", "0" },
    { "GamePadVibrationStrength", "1" }, { "GamePadFactionColor", "1" }, { "GamePadTouchCursorEnable", "1" },
    { "GamePadTouchCursorMoveThreshold", "0.042" }, { "GamePadTouchCursorAccel", "1.0" },
    { "GamePadTouchCursorSpeed", "1.0" }, { "GamePadTouchTapMaxMs", "200" }, { "GamePadTouchTapButtons", "0" },
    { "GamePadTouchTapOnlyClick", "1" }, { "GamePadTouchTapRightClick", "0" },
    { "GamePadAnalogMovement", "0" }, { "GamePadRunThreshold", "0.5" }, { "GamePadTurnWithCamera", "1" },
    { "GamePadFaceMovementMaxAngle", "0" }, { "GamePadFaceMovementMaxAngleCombat", "180" },
    { "GamePadTankTurnSpeed", "0" }, { "GamePadCameraYawSpeed", "1" }, { "GamePadCameraPitchSpeed", "1" },
    { "GamePadCameraLookMaxPitch", "0" }, { "GamePadCameraLookMaxYaw", "0" }, { "GamePadOverlapMouseMs", "2000" },
    { "GamePadCursorSpeedStart", "0.1" }, { "GamePadCursorSpeedAccel", "2" }, { "GamePadCursorSpeedMax", "1" },
    { "GamePadCursorAutoEnable", "1" }, { "GamePadCursorOnLogin", "1" }, { "GamePadCursorCentering", "0" },
    { "GamePadCursorCenteredEmulation", "1" }, { "GamePadCursorAutoDisableSticks", "2" },
    { "GamePadCursorAutoDisableJump", "1" }, { "GamePadCursorPushCamera", "1" },
    { "GamePadCursorForTargeting", "1" }, { "CursorCenteredYPos", "0.6" },
    { "GamepadPossessBarOverride", "1" }, { "GamepadStanceBarOverride", "3" },
    { "GamepadCompassCustomFilterBoss", "0" }, { "GamepadCompassCustomFilterCritter", "0" },
    { "GamepadCompassCustomFilterEnemy", "0" }, { "GamepadCompassCustomFilterFriendly", "0" },
    { "GamepadCompassCustomFilterParty", "0" }, { "GamepadEnableReticleSwingTimer", "1" },
    { "GamepadHudModifierUsesToggle", "0" }, { "GamepadRaidTargetingHoverMode", "0" },
    { "GamepadShowPersistentInputLegend", "1" }, { "GamepadSwapFriendlyTargetActions", "0" },
    { "GamepadSwapHostileTargetActions", "0" }, { "GamepadSwapTargetModifiers", "0" },
    { "GamepadTabFriendlyTargetAction", "1" }, { "GamepadTabHostileTargetAction", "1" },
    { "GamepadTargetingModifierVisualDelay", "0.350000" }, { "GamepadUsePartyTargeting", "1" },
    { "SmartNavigationScrollSpeed", "5000.000000" },
}) do
    __classicapi_register_cvar(c[1], c[2])
end

-- ---- C_GamePad -----------------------------------------------------------------------------------
local BUTTONS = { [0] = "PADDUP", "PADDRIGHT", "PADDDOWN", "PADDLEFT", "PAD1", "PAD2", "PAD3", "PAD4", "PAD5",
    "PAD6", "PADLSTICK", "PADRSTICK", "PADLSHOULDER", "PADRSHOULDER", "PADLTRIGGER", "PADRTRIGGER",
    "PADLSTICKUP", "PADLSTICKRIGHT", "PADLSTICKDOWN", "PADLSTICKLEFT", "PADRSTICKUP", "PADRSTICKRIGHT",
    "PADRSTICKDOWN", "PADRSTICKLEFT", "PADPADDLE1", "PADPADDLE2", "PADPADDLE3", "PADPADDLE4", "PADFORWARD",
    "PADBACK", "PADSYSTEM", "PADSOCIAL" }
local BUTTON_CONFIG = { [0] = "Up", "Right", "Down", "Left", "Face1", "Face2", "Face3", "Face4", "Face5", "Face6",
    "LStickIn", "RStickIn", "LShoulder", "RShoulder", "LTrigger", "RTrigger", "LStickUp", "LStickRight",
    "LStickDown", "LStickLeft", "RStickUp", "RStickRight", "RStickDown", "RStickLeft", "Paddle1", "Paddle2",
    "Paddle3", "Paddle4", "Forward", "Back", "System", "Social" }
local AXES = { [0] = "LStickX", "LStickY", "RStickX", "RStickY", "GStickX", "GStickY", "PStickX", "PStickY",
    "LTrigger", "RTrigger" }
local STICKS = { [0] = "Left", "Right", "Gyro", "Pad", "Movement", "Camera", "Look", "Cursor" }
local STYLES = { [0] = "Generic", "Letters", "Reverse", "Shapes" }

local function find(names, name)
    for i = 0, table.getn(names) do
        if string.lower(names[i]) == string.lower(name) then return i end
    end
end
local function axis(name) local i = find(AXES, name) return i and AXES[i] end
local function button(name) local i = find(BUTTONS, name) or find(BUTTON_CONFIG, name) return i and BUTTONS[i] end

do
    local G = ns("C_GamePad")
    local function u32(v, text, optional)
        if v == nil and optional then return 0 end
        local n = tonumber(v)
        if not n or n < 0 or n > 4294967295 then error(text, 3) end
        return math.floor(n)
    end
    local function configID(id, text)
        if type(id) ~= "table" then error(text, 3) end
        return u32(id.vendorID, text, true), u32(id.productID, text, true)
    end
    -- The configs addons applied (layer 2) and the ones being edited (layer 3), by "vendor:product".
    local applied, staging, seeded = {}, {}, false
    local function copy(t)
        if type(t) ~= "table" then return t end
        local out = {}
        for k, v in pairs(t) do out[k] = copy(v) end
        return out
    end
    local function seed()
        if not seeded then staging, seeded = copy(applied), true end
    end
    local function sorted(t, less)
        local keys = {}
        for k in pairs(t) do table.insert(keys, k) end
        table.sort(keys, less)
        return keys
    end
    local function pushID(c)
        return { vendorID = c.vendor ~= 0 and c.vendor or nil, productID = c.product ~= 0 and c.product or nil }
    end

    G.IsEnabled = function() return false end
    G.GetCombinedDeviceID = function() return 5 end
    G.GetActiveDeviceID = function()
        local id = cvarNumber("GamePadSingleActiveID", 0)
        return id >= 1 and id <= 5 and math.floor(id) or 5
    end
    G.GetAllDeviceIDs = function() return {} end
    G.GetAllConfigIDs = function()
        seed()
        local out = {}
        for _, k in ipairs(sorted(staging, function(a, b)
            a, b = staging[a], staging[b]
            if a.vendor ~= b.vendor then return a.vendor < b.vendor end
            return a.product < b.product
        end)) do table.insert(out, pushID(staging[k])) end
        return out
    end

    local GET = "Usage: local config = C_GamePad.GetConfig(configID)"
    local function entries(map, order)
        local out = {}
        for _, k in ipairs(sorted(map, order and function(a, b) return find(order, a) < find(order, b) end)) do
            local e = copy(map[k])
            table.insert(out, e)
        end
        return out
    end
    G.GetConfig = function(id)
        local vendor, product = configID(id, GET)
        seed()
        local c = staging[vendor .. ":" .. product]
        if not c then return nil end
        return { comment = c.comment, name = c.name ~= "" and c.name or nil, configID = pushID(c),
            labelStyle = c.labelStyle, rawButtonMappings = entries(c.rawButtons), rawAxisMappings = entries(c.rawAxes),
            axisConfigs = entries(c.axes, AXES), stickConfigs = entries(c.sticks, STICKS) }
    end

    local SET = "Usage: C_GamePad.SetConfig(config)"
    local function text(v)
        if v == nil then return nil end
        if type(v) ~= "string" and type(v) ~= "number" then error(SET, 4) end
        return tostring(v)
    end
    local function number(v)
        if v == nil then return nil end
        if not tonumber(v) then error(SET, 4) end
        return tonumber(v)
    end
    -- "None" and an unknown name are no name.
    local function named(v, reader) v = text(v) return v and reader(v) end
    local function each(list, fn)
        if type(list) ~= "table" then error(SET, 3) end
        local i = 1
        while list[i] ~= nil do
            if type(list[i]) ~= "table" then error(SET, 3) end
            fn(list[i])
            i = i + 1
        end
    end
    local function merge(map, key, e)
        map[key] = map[key] or {}
        for k, v in pairs(e) do map[key][k] = v end
    end
    G.SetConfig = function(config)
        if type(config) ~= "table" then error(SET, 2) end
        local vendor, product = configID(config.configID, SET)
        local style = text(config.labelStyle)
        style = style and STYLES[find(STYLES, style) or -1]
        local new = { comment = text(config.comment), name = config.name and string.sub(text(config.name), 1, 255),
            labelStyle = style, rawButtons = {}, rawAxes = {}, axes = {}, sticks = {} }
        each(config.rawButtonMappings, function(e)
            local raw = u32(e.rawIndex, SET)
            local a, value = named(e.axis, axis), number(e.axisValue)
            merge(new.rawButtons, raw, { rawIndex = raw, button = named(e.button, button),
                axis = value and a, axisValue = a and value, comment = text(e.comment) })
        end)
        each(config.rawAxisMappings, function(e)
            local raw = u32(e.rawIndex, SET)
            merge(new.rawAxes, raw, { rawIndex = raw, axis = named(e.axis, axis), comment = text(e.comment) })
        end)
        each(config.axisConfigs, function(e)
            if text(e.axis) == nil then error(SET, 3) end
            local a = axis(text(e.axis))
            local c = { axis = a, shift = number(e.shift), scale = number(e.scale), deadzone = number(e.deadzone),
                comment = text(e.comment) }
            local threshold, pos, neg = number(e.buttonThreshold), text(e.buttonPos), text(e.buttonNeg)
            if threshold and (pos or neg) then
                c.buttonThreshold, c.buttonPos, c.buttonNeg = threshold, pos and button(pos), neg and button(neg)
            end
            if a then merge(new.axes, a, c) end
        end)
        each(config.stickConfigs, function(e)
            if text(e.stick) == nil then error(SET, 3) end
            local s = find(STICKS, text(e.stick))
            local c = { stick = s and STICKS[s], axisX = named(e.axisX, axis), axisY = named(e.axisY, axis),
                deadzone = number(e.deadzone), deadzoneX = number(e.deadzoneX), deadzoneY = number(e.deadzoneY),
                comment = text(e.comment) }
            if s then merge(new.sticks, STICKS[s], c) end
        end)
        seed()
        local key = vendor .. ":" .. product
        local old = staging[key] or { vendor = vendor, product = product, rawButtons = {}, rawAxes = {}, axes = {}, sticks = {} }
        old.comment, old.name = new.comment or old.comment, new.name or old.name
        old.labelStyle = new.labelStyle or old.labelStyle
        for _, part in ipairs({ "rawButtons", "rawAxes", "axes", "sticks" }) do
            for k, e in pairs(new[part]) do merge(old[part], k, e) end
        end
        staging[key] = old
    end
    G.DeleteConfig = function(id)
        local vendor, product = configID(id, "Usage: C_GamePad.DeleteConfig(configID)")
        staging[vendor .. ":" .. product] = nil
    end
    G.ApplyConfigs = function() applied = copy(staging) end

    G.GetDeviceMappedState = function(id)
        u32(id, "Usage: local state = C_GamePad.GetDeviceMappedState([deviceID])", true)
        return nil
    end
    G.GetDeviceRawState = function(id)
        u32(id, "Usage: local rawState = C_GamePad.GetDeviceRawState(deviceID)")
        return nil
    end
    G.GetPowerLevel = function(id)
        u32(id, "Usage: local powerLevel = C_GamePad.GetPowerLevel([deviceID])", true)
        return 5 -- Unknown
    end

    local led
    G.GetLedColor = function()
        local c = led or { 0, 0, 0 }
        local r, g, b = c[1] * 0.003921569, c[2] * 0.003921569, c[3] * 0.003921569
        return CreateColor and CreateColor(r, g, b) or { r = r, g = g, b = b }
    end
    G.SetLedColor = function(color)
        local out = {}
        for i, k in ipairs({ "r", "g", "b" }) do
            local v = type(color) == "table" and tonumber(color[k])
            if not v then error("Usage: C_GamePad.SetLedColor(color)", 2) end
            out[i] = math.floor(math.max(0, math.min(1, v)) * 255 + 0.5)
        end
        led = out
    end
    G.ClearLedColor = function() led = nil end
    G.SetVibration = function(kind, intensity)
        if type(kind) ~= "string" or not tonumber(intensity) then
            error("Usage: C_GamePad.SetVibration(vibrationType, intensity)", 2)
        end
    end
    G.StopVibration = function() end
    G.AddSDLMapping = function(platform, mapping)
        local p = tonumber(platform)
        if not p or math.mod(math.floor(p), 256) > 1 or type(mapping) ~= "string" then
            error("Usage: local success = C_GamePad.AddSDLMapping(platform, mapping)", 2)
        end
        return false
    end
    G.ButtonBindingToIndex = function(name)
        if type(name) ~= "string" then
            error("Usage: local buttonIndex = C_GamePad.ButtonBindingToIndex(bindingName)", 2)
        end
        return find(BUTTONS, name)
    end
    local function byIndex(names, text)
        return function(index) return names[math.mod(u32(index, text), 256)] end
    end
    G.ButtonIndexToBinding =
        byIndex(BUTTONS, "Usage: local bindingName = C_GamePad.ButtonIndexToBinding(buttonIndex)")
    G.ButtonIndexToConfigName =
        byIndex(BUTTON_CONFIG, "Usage: local configName = C_GamePad.ButtonIndexToConfigName(buttonIndex)")
    G.AxisIndexToConfigName = byIndex(AXES, "Usage: local configName = C_GamePad.AxisIndexToConfigName(axisIndex)")
    G.StickIndexToConfigName =
        byIndex(STICKS, "Usage: local configName = C_GamePad.StickIndexToConfigName(stickIndex)")

    local hover = true
    G.SetAllowHoverEventsWithFreeLook = function(enable)
        if type(enable) ~= "boolean" then error("Usage: C_GamePad.SetAllowHoverEventsWithFreeLook(enable)", 2) end
        if enable == hover then return end
        hover = enable
        __classicapi_fire("GAME_PAD_ALLOW_HOVER_EVENTS_WITH_FREE_LOOK_CHANGED", enable)
    end
    G.GetAllowHoverEventsWithFreeLook = function() return hover end

    local E = ns("Enum")
    E.GamePadPowerLevel = E.GamePadPowerLevel or { Critical = 0, Low = 1, Medium = 2, High = 3, Wired = 4, Unknown = 5 }
    E.ClientPlatformType = E.ClientPlatformType or { Windows = 0, Macintosh = 1 }
end

-- ---- C_GamepadUI (gamepad/ActionStorage.cpp) -----------------------------------------------------
do
    local U = ns("C_GamepadUI")
    U.GetFirstGamepadActionStorageSlotIndex = function() return 181 end
    U.GetFirstGamepadPetActionStorageSlotIndex = function() return 11 end
    local function within(name, arg, first, last)
        return function(index)
            local n = tonumber(index)
            if not n or n < 1 then
                error("Usage: local isValid = C_GamepadUI." .. name .. "(" .. arg .. ")", 2)
            end
            n = math.floor(n)
            return n >= first and n <= last
        end
    end
    U.IsValidGamepadActionStorageSlotIndex =
        within("IsValidGamepadActionStorageSlotIndex", "gamepadActionStorageSlotIndex", 181, 360)
    U.IsValidGamepadPossessBarStorageSlotIndex =
        within("IsValidGamepadPossessBarStorageSlotIndex", "gamepadPossessBarStorageSlotIndex", 11, 18)

    local E = ns("Enum")
    E.GamepadPossessBarOverride = { SpecialPageTopBar = 1 }
    E.GamepadStanceBarOverride = { None = 1 }
    for i, name in ipairs({ "Page1LeftBar", "Page1RightBar", "Page1BottomBar", "Page2TopBar", "Page2LeftBar",
        "Page2RightBar", "Page2BottomBar", "Page3TopBar", "Page3LeftBar", "Page3RightBar", "Page3BottomBar" }) do
        E.GamepadPossessBarOverride[name], E.GamepadStanceBarOverride[name] = i + 1, i + 1
    end
    ns("Constants").GamepadActionBarConstants = {
        NUM_SLOTS_PER_GAMEPAD_ACTION_BAR_GROUP = 4,
        NUM_GROUPS_PER_GAMEPAD_ACTION_BAR = 2,
        NUM_SLOTS_PER_GAMEPAD_ACTION_BAR = 8,
        NUM_PAGEABLE_BARS_IN_GAMEPAD_ACTION_BAR_PAGE_UNIT = 4,
        NUM_PAGEABLE_SLOTS_PER_GAMEPAD_ACTION_BAR_PAGE_UNIT_STANDARD_PAGE = 32,
        NUM_RESERVED_SLOTS_PER_GAMEPAD_ACTION_BAR_PAGE_UNIT = 4,
        NUM_PAGES_PER_GAMEPAD_ACTION_BAR_PAGE_UNIT = 4,
        NUM_STANDARD_PAGES_PER_GAMEPAD_ACTION_BAR_PAGE_UNIT = 3,
        GAMEPAD_ACTION_BAR_PAGE_UNIT_SPECIAL_PAGE_INDEX = 4,
        NUM_PAGEABLE_SLOTS_PER_GAMEPAD_ACTION_BAR_PAGE_UNIT = 96,
        NUM_GAMEPAD_STANCE_ACTION_BARS = 5,
    }

    -- The override events: a frame after the change, with the value before the frame's first one.
    local watched = { GamepadPossessBarOverride = "GAMEPAD_POSSESS_BAR_OVERRIDE_CHANGED",
        GamepadStanceBarOverride = "GAMEPAD_STANCE_BAR_OVERRIDE_CHANGED" }
    local last = {}
    local f = CreateFrame("Frame")
    f:SetScript("OnUpdate", function()
        for cvar, event in pairs(watched) do
            local now = int(cvarNumber(cvar, 0))
            local before = last[cvar]
            last[cvar] = now
            if before and before ~= now then __classicapi_fire(event, before, now) end
        end
    end)
end

-- ---- Cursor and freelook -------------------------------------------------------------------------
do
    CanGamePadControlCursor = function() return false end
    -- Cursor control needs a connected gamepad, so it stays off.
    IsGamePadCursorControlEnabled = function() return false end
    SetGamePadCursorControl = function() end
    local freelook = false
    CanAutoSetGamePadCursorControl = function(on)
        return on and freelook and cvarNumber("GamePadCursorAutoEnable", 0) ~= 0 or false
    end
    IsGamePadFreelookEnabled = function() return freelook end
    SetGamePadFreeLook = function(on)
        on = on and true or false
        if on == freelook then return end
        freelook = on
        __classicapi_fire("GAME_PAD_ACTIVE_CHANGED", on)
    end
    IsUsingGamepad = function() return false end
    local x, y, moved
    local f = CreateFrame("Frame")
    f:SetScript("OnUpdate", function()
        local nx, ny = GetCursorPosition()
        if x and (nx ~= x or ny ~= y) then moved = GetTime() end
        x, y = nx, ny
    end)
    IsUsingMouse = function()
        return moved ~= nil and (GetTime() - moved) * 1000 < cvarNumber("GamePadOverlapMouseMs", 0)
    end
    IsCursorVisible = function() return not (IsMouselooking and IsMouselooking()) end
    GetCursorCenterPosition = function()
        local scale = UIParent and UIParent:GetEffectiveScale() or 1
        return GetScreenWidth() * scale * 0.5, GetScreenHeight() * scale * cvarNumber("CursorCenteredYPos", 0.6)
    end
    IsBindingForGamePad = function(key)
        if type(key) ~= "string" and type(key) ~= "number" then usage('IsBindingForGamePad("KEY")') end
        key = tostring(key)
        local at = string.find(key, "PAD", 1, true)
        return at ~= nil and (at == 1 or string.sub(key, at - 1, at - 1) == "-")
    end
    SetPreferredGamepadInteractTarget = function(unit)
        if unit ~= nil and type(unit) ~= "string" and type(unit) ~= "number" then
            usage("SetPreferredGamepadInteractTarget([unit])")
        end
    end
end

-- ---- Frame switches ------------------------------------------------------------------------------
do
    local buttons, sticks = setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })
    local SWITCH = { OnGamePadButtonDown = buttons, OnGamePadButtonUp = buttons, OnGamePadStick = sticks }
    local seen = {}
    local function add(kind)
        local ok, probe = pcall(CreateFrame, kind)
        if not ok or not probe then return end
        probe:Hide()
        local m = getmetatable(probe).__index
        if type(m) ~= "table" or seen[m] then return end
        seen[m] = true
        m.EnableGamePadButton = function(self, on) buttons[self] = (on == nil or on) and true or nil end
        m.IsGamePadButtonEnabled = function(self) return buttons[self] or false end
        m.EnableGamePadStick = function(self, on) sticks[self] = (on == nil or on) and true or nil end
        m.IsGamePadStickEnabled = function(self) return sticks[self] or false end
        -- Setting one of the scripts turns its input on.
        local set = m.SetScript
        m.SetScript = function(self, name, fn)
            local on = fn and SWITCH[name]
            if on then on[self] = true end
            return set(self, name, fn)
        end
    end
    for _, kind in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "Slider", "ScrollFrame", "StatusBar",
        "MessageFrame", "ScrollingMessageFrame", "SimpleHTML", "Model", "PlayerModel", "DressUpModel",
        "ColorSelect", "Minimap", "GameTooltip" }) do
        add(kind)
    end
end

-- `%` as a function (luasyntax/Transpile.cpp): the result takes the sign of b.
__mod = function(a, b)
    a, b = tonumber(a), tonumber(b)
    if not a or not b then error("attempt to perform arithmetic (modulo) on a non-number value", 2) end
    return a - math.floor(a / b) * b
end

do
    local host = CreateFrame("Frame")
    host:Hide()
    -- Model:SetPortraitClip(enabled) (model/PortraitClip.cpp): the picture cut to the ellipse in the
    -- pane.
    for _, kind in ipairs({ "Model", "PlayerModel", "DressUpModel", "TabardModel" }) do
        local ok, pane = pcall(CreateFrame, kind)
        if ok then
            pane:Hide()
            getmetatable(pane).__index.SetPortraitClip = function(self, enabled)
                local on = enabled and true or false
                __classicapi_pane_round(self, on)
                return on
            end
        end
    end
    -- texture:GetCorners() (texture/Transform.cpp), a debug reading: the drawn corners (upper left,
    -- lower left, upper right, lower right) and the rect's bottom, left, top and right, in the
    -- engine's layout units, where the screen's diagonal is 1.
    getmetatable(host:CreateTexture()).__index.GetCorners = function(self)
        if type(self) ~= "table" or not self.GetTexture then error("Usage: texture:GetCorners()", 2) end
        local left, right, top, bottom = self:GetLeft(), self:GetRight(), self:GetTop(), self:GetBottom()
        if not left or not top then return 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 end
        local ui, own = UIParent:GetEffectiveScale(), self:GetParent():GetEffectiveScale()
        local w, h = GetScreenWidth() * ui, GetScreenHeight() * ui
        local unit = own / math.sqrt(w * w + h * h)
        left, right, top, bottom = left * unit, right * unit, top * unit, bottom * unit
        local out = { left, top, left, bottom, right, top, right, bottom }
        for i = 1, 4 do
            local x, y = self:GetVertexOffset(i)
            out[i * 2 - 1], out[i * 2] = out[i * 2 - 1] + x * unit, out[i * 2] + y * unit
        end
        local angle, px, py = self:GetRotation()
        if angle and angle ~= 0 then
            local cx = left + (right - left) * (px or 0.5)
            local cy = bottom + (top - bottom) * (py or 0.5)
            local cos, sin = math.cos(angle), math.sin(angle)
            for i = 1, 7, 2 do
                local x, y = out[i] - cx, out[i + 1] - cy
                out[i], out[i + 1] = cx + x * cos - y * sin, cy + x * sin + y * cos
            end
        end
        return out[1], out[2], out[3], out[4], out[5], out[6], out[7], out[8], bottom, left, top, right
    end
end
