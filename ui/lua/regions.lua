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

-- frame/GuidEvent.cpp: a unit event for units named by GUID, arg1 the GUID. The core raises the
-- event for each token the unit has (SuperWoW's for its GUID); one frame hears one of them.
local by_event, listener = {}, nil
local heard = weak()
local function guid_of(unit)
    if type(unit) ~= "string" then return nil end
    if string.find(unit, "^0[xX]%x+$") then return string.upper(string.sub(unit, 3)) end
    local guid = UnitGUID and UnitGUID(unit)
    return guid and string.upper(string.gsub(guid, "^0[xX]", ""))
end
local function hear()
    local rows = by_event[event]
    if not rows then return end
    local guid = guid_of(arg1)
    if not guid then return end
    local name, now, original = event, GetTime(), arg1
    for frame, guids in pairs(rows) do
        local own = guids[guid]
        if own then
            local seen = heard[frame]
            local key = name .. guid
            if not seen or seen.at ~= now then
                seen = { at = now }
                heard[frame] = seen
            end
            local f = not seen[key] and frame:GetScript("OnEvent")
            seen[key] = true
            if f then
                local old = this
                this, arg1 = frame, own
                local ok, err = pcall(f, frame, name, own, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9)
                this, event, arg1 = old, name, original
                if not ok then geterrorhandler()(err) end
            end
        end
    end
end
local function drop(frame, name)
    local rows = by_event[name]
    if not (rows and rows[frame]) then return false end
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
        if not string.find(name, "^UNIT_") then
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
        end
        if not by_event[name] then
            by_event[name] = weak()
            pcall(listener.RegisterEvent, listener, name)
        end
        local old = by_event[name][self]
        local same = old and table.getn(old) == table.getn(guids)
        for i = 1, table.getn(guids) do same = same and old[i] == guids[i] end
        by_event[name][self] = guids
        return not same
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
