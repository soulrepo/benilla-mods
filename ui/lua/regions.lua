-- Scripts and mouse input on textures and font strings (frame/RegionScripts.cpp,
-- frame/RegionInput.cpp), scripted input, clicks passed on, GUID events and source locations.
-- The walks under the cursor are the core's (script/octo_region_input.rs).

local host = CreateFrame("Frame")
host:Hide()
local texture = getmetatable(host:CreateTexture()).__index
local fontstring = getmetatable(host:CreateFontString()).__index
local frames = {}
for _, kind in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider", "StatusBar",
    "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel", "DressUpModel", "TabardModel",
    "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap", "Cooldown" }) do
    local ok, f = pcall(CreateFrame, kind)
    local m = ok and f and getmetatable(f) and getmetatable(f).__index
    if type(m) == "table" then
        if f.Hide then f:Hide() end
        table.insert(frames, m)
    end
end

local function weak() return setmetatable({}, { __mode = "k" }) end
local function label(self) return (self.GetName and self:GetName()) or "<unnamed>" end
local function flag(v) return not (v == nil or v == false or v == 0) end
local function bool_arg(v, usage)
    if v == nil then return true end
    if type(v) == "boolean" then return v end
    if type(v) == "number" then return v ~= 0 end
    error(usage, 3)
end
local BUTTONS = { leftbutton = "LeftButton", rightbutton = "RightButton", middlebutton = "MiddleButton",
    button4 = "Button4", button5 = "Button5" }

-- ── Region scripts ──────────────────────────────────────────────────────────────────────────

local SCRIPTS = {}
for _, name in ipairs({ "OnLoad", "OnShow", "OnHide", "OnEnter", "OnLeave", "OnMouseDown", "OnMouseUp",
    "OnMouseWheel" }) do
    SCRIPTS[string.lower(name)] = name
end
local scripts = weak()

-- Called by the core and the XML loader.
function __classicapi_region_run(region, name, a1, a2)
    local own = scripts[region]
    local f = own and own[name]
    if not f then return end
    local old_this, old1, old2 = this, arg1, arg2
    this, arg1, arg2 = region, a1, a2
    local ok, err = pcall(f, region, a1, a2)
    this, arg1, arg2 = old_this, old1, old2
    if not ok then geterrorhandler()(err) end
end
local run = __classicapi_region_run

-- OnShow and OnHide of the region's own Show and Hide; its frame's come from the core.
local function watch(region)
    local own = scripts[region] or {}
    local shows = own.OnShow or own.OnHide
    if shows and not rawget(region, "Show") then
        local class = getmetatable(region).__index
        rawset(region, "Show", function(self)
            local was = self:IsVisible()
            class.Show(self)
            if not was and self:IsVisible() then run(self, "OnShow") end
        end)
        rawset(region, "Hide", function(self)
            local was = self:IsVisible()
            class.Hide(self)
            if was and not self:IsVisible() then run(self, "OnHide") end
        end)
    end
    __classicapi_region_watch(region, shows and true or false, own.OnMouseWheel and true or false)
end

local function script_name(self, name, verb, rest)
    if type(name) ~= "string" and type(name) ~= "number" then
        error("Usage: " .. label(self) .. ":" .. verb .. "(\"type\"" .. rest .. ")", 3)
    end
    return SCRIPTS[string.lower(name)]
end
local function no_script(self, name)
    error(label(self) .. " doesn't have a \"" .. tostring(name) .. "\" script", 3)
end

local inputs = weak()
local function input(self) return inputs[self] or {} end
local function set_input(self, key, value)
    local s = inputs[self]
    if not s then
        s = {}
        inputs[self] = s
    end
    s[key] = value or nil
    __classicapi_region_input(self, s.motion or false, s.click or false, s.wheel or false,
        s.pmotion or false, s.pclicks or false, s.pass or {})
end

for _, m in ipairs({ texture, fontstring }) do
    m.HasScript = function(self, name)
        return script_name(self, name, "HasScript", "") and 1 or nil
    end
    m.GetScript = function(self, name, binding)
        local slot = script_name(self, name, "GetScript", "")
        if not slot then no_script(self, name) end
        if binding ~= nil and binding ~= 2 then return nil end
        return scripts[self] and scripts[self][slot]
    end
    m.SetScript = function(self, name, ...)
        local f = arg[1]
        if arg.n < 1 or f ~= nil and type(f) ~= "function" then
            error("Usage: " .. label(self) .. ":SetScript(\"type\", function)", 2)
        end
        local slot = script_name(self, name, "SetScript", ", function")
        if not slot then no_script(self, name) end
        scripts[self] = scripts[self] or {}
        scripts[self][slot] = f
        watch(self)
    end
    m.HookScript = function(self, name, hook, binding)
        if type(hook) ~= "function" then
            error("Usage: " .. label(self) .. ":HookScript(\"type\", function)", 2)
        end
        local slot = script_name(self, name, "HookScript", ", function")
        if not slot then no_script(self, name) end
        if binding ~= nil and binding ~= 2 then return false end
        local old = scripts[self] and scripts[self][slot]
        self:SetScript(slot, not old and hook or function(a, b, c)
            old(a, b, c)
            hook(a, b, c)
        end)
        return true
    end

    m.EnableMouse = function(self, on)
        set_input(self, "motion", flag(on))
        set_input(self, "click", flag(on))
    end
    m.IsMouseEnabled = function(self) return input(self).motion and input(self).click or false end
    local function pair(set, get, key, usage)
        m[set] = function(self, on)
            if usage and on == nil then error("Usage: self:" .. set .. "(propagate)", 2) end
            set_input(self, key, flag(on))
        end
        m[get] = function(self) return input(self)[key] or false end
    end
    pair("SetMouseMotionEnabled", "IsMouseMotionEnabled", "motion")
    pair("EnableMouseMotion", "IsMouseMotionEnabled", "motion")
    pair("SetMouseClickEnabled", "IsMouseClickEnabled", "click")
    pair("EnableMouseWheel", "IsMouseWheelEnabled", "wheel")
    pair("SetPropagateMouseMotion", "CanPropagateMouseMotion", "pmotion", true)
    pair("SetPropagateMouseClicks", "CanPropagateMouseClicks", "pclicks", true)
    m.SetPassThroughButtons = function(self, ...)
        local names = {}
        for i = 1, arg.n do
            if type(arg[i]) ~= "string" then
                error("Usage: self:SetPassThroughButtons([button1, ...])", 2)
            end
            local name = BUTTONS[string.lower(arg[i])]
            if name then table.insert(names, name) end
        end
        set_input(self, "pass", names[1] and names)
    end
    m.IsMouseMotionFocus = function(self)
        for _, object in ipairs(__classicapi_mouse_foci()) do
            if object == self then return true end
        end
        return false
    end
end

function GetMouseFoci() return __classicapi_mouse_foci() end

-- GLOBAL_REGION_MOUSE_DOWN / _UP(region, button); the region is nil over the world.
local edge = {}
function __classicapi_region_mouse(down, object, button)
    edge[1], edge[2] = object, button
    __classicapi_fire_entry(down and "GLOBAL_REGION_MOUSE_DOWN" or "GLOBAL_REGION_MOUSE_UP", edge, 2)
end

-- ── Every object ────────────────────────────────────────────────────────────────────────────

local function scripted(m)
    m.FocusEnter = function(self, motion)
        __classicapi_scripted_focus(self, true, bool_arg(motion, "Usage: self:FocusEnter([fromMouseMotion])"))
    end
    m.FocusExit = function(self, motion)
        __classicapi_scripted_focus(self, false, bool_arg(motion, "Usage: self:FocusExit([fromMouseMotion])"))
    end
    local function button(name, down)
        m[name] = function(self, which)
            if which ~= nil and type(which) ~= "string" and type(which) ~= "number" then
                error("Usage: self:" .. name .. "([button])", 2)
            end
            which = which == nil and "LeftButton" or BUTTONS[string.lower(which)] or "UNKNOWN"
            __classicapi_scripted_button(self, down, which)
        end
    end
    button("MouseDown", true)
    button("MouseUp", false)
    m.GetSourceLocation = function(self) return __classicapi_source(self) end
    -- Takes forbidden aspects and keeps none, as upstream: nothing here is restricted.
    m.AddForbiddenAspects = function(self, aspects)
        if not tonumber(aspects) then
            error("bad argument #1 to `AddForbiddenAspects' (number expected)", 2)
        end
    end
end
scripted(texture)
scripted(fontstring)

-- ── Frames ──────────────────────────────────────────────────────────────────────────────────

local clicks = weak()

-- The unit events, which RegisterUnitEvent and RegisterGUIDEvent take (frame/UnitEvent.cpp).
local UNIT_EVENTS = {}
for _, name in ipairs({
    "ARENA_CROWD_CONTROL_SPELL_UPDATE", "HONOR_XP_UPDATE", "INCOMING_RESURRECT_CHANGED",
    "INCOMING_SUMMON_CHANGED", "KNOWN_TITLES_UPDATE", "LOSS_OF_CONTROL_ADDED",
    "LOSS_OF_CONTROL_UPDATE", "NAME_PLATE_UNIT_BEHIND_CAMERA_CHANGED", "PARTY_MEMBER_DISABLE",
    "PARTY_MEMBER_ENABLE", "PLAYER_DAMAGE_DONE_MODS", "PLAYER_FLAGS_CHANGED",
    "PLAYER_GAINS_VEHICLE_DATA", "PLAYER_GUILD_UPDATE", "PLAYER_LOSES_VEHICLE_DATA",
    "PLAYER_MAX_LEVEL_UPDATE", "PLAYER_PVP_KILLS_CHANGED", "PLAYER_PVP_RANK_CHANGED",
    "PLAYER_SPECIALIZATION_CHANGED", "PLAYER_TARGET_SET_ATTACKING", "PLAYER_TRIAL_XP_UPDATE",
    "PLAYER_XP_UPDATE", "PVP_TIMER_UPDATE", "READY_CHECK_CONFIRM", "UNIT_ABSORB_AMOUNT_CHANGED",
    "UNIT_ARENA_COOLDOWNS_UPDATE", "UNIT_ATTACK", "UNIT_ATTACK_POWER", "UNIT_ATTACK_SPEED",
    "UNIT_AURA", "UNIT_AURA_BLOCKED", "UNIT_AURA_BLOCK_LIST_CLEARED",
    "UNIT_CLASSIFICATION_CHANGED", "UNIT_COMBAT", "UNIT_CONNECTION", "UNIT_CTR_OPTIONS",
    "UNIT_DAMAGE", "UNIT_DEFENSE", "UNIT_DISPLAYPOWER", "UNIT_DISTANCE_CHECK_UPDATE",
    "UNIT_ENTERED_VEHICLE", "UNIT_ENTERING_VEHICLE", "UNIT_EXITED_VEHICLE",
    "UNIT_EXITING_VEHICLE", "UNIT_FACTION", "UNIT_FLAGS", "UNIT_FORM_CHANGED", "UNIT_HAPPINESS",
    "UNIT_HEALTH", "UNIT_HEALTH_FREQUENT", "UNIT_HEAL_ABSORB_AMOUNT_CHANGED",
    "UNIT_HEAL_PREDICTION", "UNIT_INVENTORY_CHANGED", "UNIT_IN_RANGE_UPDATE", "UNIT_LEVEL",
    "UNIT_MANA", "UNIT_MAXHEALTH", "UNIT_MAXPOWER", "UNIT_MAX_HEALTH_MODIFIERS_CHANGED",
    "UNIT_MODEL_CHANGED", "UNIT_NAME_UPDATE", "UNIT_OTHER_PARTY_CHANGED", "UNIT_PET",
    "UNIT_PET_EXPERIENCE", "UNIT_PET_TRAINING_POINTS", "UNIT_PHASE", "UNIT_PORTRAIT_UPDATE",
    "UNIT_POWER_BAR_HIDE", "UNIT_POWER_BAR_SHOW", "UNIT_POWER_BAR_TIMER_UPDATE",
    "UNIT_POWER_FREQUENT", "UNIT_POWER_UPDATE", "UNIT_QUEST_LOG_CHANGED", "UNIT_RANGEDDAMAGE",
    "UNIT_RANGED_ATTACK_POWER", "UNIT_RESISTANCES", "UNIT_SCALING_INFO_UPDATE",
    "UNIT_SPELLCAST_CHANNEL_START", "UNIT_SPELLCAST_CHANNEL_STOP",
    "UNIT_SPELLCAST_CHANNEL_UPDATE", "UNIT_SPELLCAST_DELAYED", "UNIT_SPELLCAST_EMPOWER_START",
    "UNIT_SPELLCAST_EMPOWER_STOP", "UNIT_SPELLCAST_EMPOWER_UPDATE", "UNIT_SPELLCAST_FAILED",
    "UNIT_SPELLCAST_FAILED_QUIET", "UNIT_SPELLCAST_INTERRUPTED", "UNIT_SPELLCAST_INTERRUPTIBLE",
    "UNIT_SPELLCAST_NOT_INTERRUPTIBLE", "UNIT_SPELLCAST_RETICLE_CLEAR",
    "UNIT_SPELLCAST_RETICLE_TARGET", "UNIT_SPELLCAST_SENT", "UNIT_SPELLCAST_START",
    "UNIT_SPELLCAST_STOP", "UNIT_SPELLCAST_SUCCEEDED",
    "UNIT_SPELL_DIMINISH_CATEGORY_STATE_UPDATED", "UNIT_SPELL_HASTE", "UNIT_STATS", "UNIT_TARGET",
    "UNIT_TARGETABLE_CHANGED", "UNIT_THREAT_LIST_UPDATE", "UNIT_THREAT_SITUATION_UPDATE",
    "UNIT_DYNAMIC_FLAGS", "UNIT_ENERGY", "UNIT_FOCUS", "UNIT_LOYALTY", "UNIT_MAXENERGY",
    "UNIT_MAXFOCUS", "UNIT_MAXHAPPINESS", "UNIT_MAXMANA", "UNIT_MAXRAGE", "UNIT_RAGE",
    "UNIT_AURA_DELTA", "UNIT_AREA_CHANGED", "UNIT_VISIBILITY_CHANGED",
}) do UNIT_EVENTS[name] = true end

-- frame/GuidEvent.cpp: a unit event for units named by GUID, arg1 the GUID, once per event for the
-- unit. A registered unit is watched, with no token naming it too (__classicapi_guid_watch): the
-- fan-outs end with its delivery (__classicapi_guid_fire). An event another path fires, for tokens
-- alone, is heard from the first token of the unit it names.
local by_event, listener = {}, nil
local heard = weak()
local watched = {}   -- guid -> how many (frame, event) rows name it
local function guid_of(unit)
    if type(unit) ~= "string" then return nil end
    if string.find(unit, "^0[xX]%x+$") then return string.upper(string.sub(unit, 3)) end
    local guid = UnitGUID and UnitGUID(unit)
    return guid and string.upper(string.gsub(guid, "^0[xX]", ""))
end
-- The fan-out so far is remembered per frame until it ends, so a unit's second token is not heard
-- again; `done` ends it.
local function deliver(name, guid, done, a2, a3, a4, a5, a6, a7, a8, a9)
    local rows = by_event[name]
    if not rows then return end
    local key, now, list = name .. guid, GetTime(), {}
    for frame, guids in pairs(rows) do
        if guids[guid] then table.insert(list, frame) end
    end
    for i = 1, table.getn(list) do
        local frame = list[i]
        local guids = rows[frame]
        local own = guids and guids[guid]   -- a handler before it may have dropped it
        if own then
            local seen = heard[frame]
            if not seen or seen.at ~= now then
                seen = { at = now }
                heard[frame] = seen
            end
            local f = not seen[key] and frame:GetScript("OnEvent")
            seen[key] = not done or nil
            if f then
                local o_this, o_event, o1, o2, o3, o4, o5, o6, o7, o8, o9 =
                    this, event, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9
                this, event, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9 =
                    frame, name, own, a2, a3, a4, a5, a6, a7, a8, a9
                local ok, err = pcall(f, frame, name, own, a2, a3, a4, a5, a6, a7, a8, a9)
                this, event, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9 =
                    o_this, o_event, o1, o2, o3, o4, o5, o6, o7, o8, o9
                if not ok then geterrorhandler()(err) end
            end
        end
    end
end
local function hear()
    if event == "CLASSICAPI_GUID_EVENT" then
        deliver(arg1, guid_of(arg2), true, arg3, arg4, arg5, arg6, arg7, arg8, arg9)
        return
    end
    local guid = guid_of(arg1)
    if guid then deliver(event, guid, false, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9) end
end
-- The end of a fan-out the Lua half fires: `event` of unit `guid`, its arguments past the unit.
function __classicapi_guid_fire(name, guid, a2, a3, a4, a5, a6, a7, a8, a9)
    local key = guid_of(guid)
    if key and watched[key] then deliver(name, key, true, a2, a3, a4, a5, a6, a7, a8, a9) end
end
-- The GUIDs registered for `event`, which a polled event checks beside its tokens.
function __classicapi_guid_event_units(name)
    local out, seen = {}, {}
    for _, guids in pairs(by_event[name] or {}) do
        for i = 1, table.getn(guids) do
            local key = guid_of(guids[i])
            if key and not seen[key] then
                seen[key] = true
                table.insert(out, "0x" .. key)
            end
        end
    end
    return out
end
local function count(guids, by)
    for i = 1, table.getn(guids) do
        local key = guid_of(guids[i])
        if key then
            local n = (watched[key] or 0) + by
            if n == by and by > 0 then __classicapi_guid_watch("0x" .. key, true) end
            if n <= 0 then
                n = nil
                __classicapi_guid_watch("0x" .. key, false)
            end
            watched[key] = n
        end
    end
end
local function drop(frame, name)
    local rows = by_event[name]
    if not (rows and rows[frame]) then return false end
    count(rows[frame], -1)
    rows[frame] = nil
    if not next(rows) then
        by_event[name] = nil
        pcall(listener.UnregisterEvent, listener, name)
    end
    return true
end

for _, m in ipairs(frames) do
    scripted(m)
    m.IsDragging = function(self) return __classicapi_dragging(self) end
    m.SetPropagateMouseClicks = function(self, on)
        if on == nil then error("Usage: self:SetPropagateMouseClicks(propagate)", 2) end
        clicks[self] = flag(on) or nil
        __classicapi_propagate_clicks(self, flag(on))
    end
    m.CanPropagateMouseClicks = function(self) return clicks[self] or false end

    local USAGE = "Usage: (\"event\", \"guid1\" [, \"guid2\", ...])"
    m.RegisterGUIDEvent = function(self, name, ...)
        if type(name) ~= "string" then error(label(self) .. ":RegisterGUIDEvent(): " .. USAGE, 2) end
        name = string.upper(name)
        if not UNIT_EVENTS[name] then
            error(label(self) .. ":RegisterGUIDEvent(): Attempt to register unknown event \"" .. name .. "\"", 2)
        end
        local guids, any = {}, false
        for i = 1, arg.n do
            if type(arg[i]) ~= "string" then break end
            local key = guid_of(arg[i])
            if key and string.find(key, "[^0]") then
                if not guids[key] then table.insert(guids, arg[i]) end
                guids[key], any = arg[i], true
            end
        end
        if not any then error(label(self) .. ":RegisterGUIDEvent(): " .. USAGE, 2) end
        if not listener then
            listener = CreateFrame("Frame")
            listener:SetScript("OnEvent", hear)
            listener:RegisterEvent("CLASSICAPI_GUID_EVENT")
        end
        if not by_event[name] then
            by_event[name] = weak()
            pcall(listener.RegisterEvent, listener, name)
        end
        local old = by_event[name][self]
        local same = old and table.getn(old) == table.getn(guids)
        for i = 1, table.getn(guids) do same = same and old[i] == guids[i] end
        if same then return false end
        count(guids, 1)
        if old then count(old, -1) end
        by_event[name][self] = guids
        return true
    end
    m.UnregisterGUIDEvent = function(self, name)
        if type(name) ~= "string" then error("Usage: self:UnregisterGUIDEvent(eventName)", 2) end
        drop(self, string.upper(name))
    end
    m.IsGUIDEventRegistered = function(self, name)
        if type(name) ~= "string" then error("Usage: self:IsGUIDEventRegistered(eventName)", 2) end
        local rows = by_event[string.upper(name)]
        local guids = rows and rows[self]
        if not guids then return false, nil end
        return true, unpack(guids)
    end
    local unregister_all = m.UnregisterAllEvents
    if unregister_all then
        m.UnregisterAllEvents = function(self)
            for name in pairs(by_event) do drop(self, name) end
            return unregister_all(self)
        end
    end
end
