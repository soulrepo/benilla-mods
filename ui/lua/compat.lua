-- Small ClassicAPI globals the installed addons reach for. Lua 5.0.

-- hooksecurefunc([table,] name, hook): run `hook` after the function, with its arguments,
-- keeping the function's own returns.
if not hooksecurefunc then
    function hooksecurefunc(t, name, hook)
        if type(t) == "string" then t, name, hook = getfenv(0), t, name end
        local orig = t[name]
        if type(orig) ~= "function" or type(hook) ~= "function" then
            error("Usage: hooksecurefunc([table,] \"name\", hook)", 2)
        end
        t[name] = function(...)
            local r = { orig(unpack(arg)) }
            hook(unpack(arg))
            return unpack(r)
        end
    end
end

-- Script handlers get the later clients' arguments: ClassicAPI calls a handler as
-- handler(self, ...) (OnEvent: self, event, ...), where 1.12 calls it with none and sets `this`,
-- `event` and arg1..argN. Both work: the globals are still set. GetScript answers the handler as
-- it was set; HookScript runs a second handler after the first, with the same arguments.
local raw = setmetatable({}, { __mode = "k" })

local function wrap(script, f)
    if script == "OnEvent" then
        return function()
            return f(this, event, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10)
        end
    end
    return function()
        return f(this, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10)
    end
end

local function patch_scripts(methods)
    local stockSet, stockGet = methods.SetScript, methods.GetScript
    if not stockSet or methods.__classicapi_scripts then return end
    methods.__classicapi_scripts = true
    methods.SetScript = function(self, script, f)
        local per = raw[self]
        if not per then per = {}; raw[self] = per end
        per[script] = f
        if type(f) == "function" then
            return stockSet(self, script, wrap(script, f))
        end
        return stockSet(self, script, f)
    end
    methods.GetScript = function(self, script)
        local per = raw[self]
        if per and per[script] ~= nil then return per[script] end
        return stockGet(self, script)
    end
    if not methods.HookScript then
        methods.HookScript = function(self, script, hook)
            local ok, prev = pcall(self.GetScript, self, script)
            if not ok then prev = nil end
            if type(prev) ~= "function" then
                return self:SetScript(script, hook)
            end
            -- A handler set in XML or by a 1.12 addon reads the globals; one set through
            -- SetScript here takes the arguments. Calling it with them suits both.
            return self:SetScript(script, function(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
                prev(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
                return hook(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
            end)
        end
    end
end

-- Frame:RegisterUnitEvent(event, unit...): registers the event. Approximate: the unit filter is
-- not applied, so the handler also hears other units (handlers mostly check arg1 anyway).
do
    local KINDS = { "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
        "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel",
        "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap" }
    for _, kind in ipairs(KINDS) do
        local ok, f = pcall(CreateFrame, kind)
        local methods = ok and f and getmetatable(f) and getmetatable(f).__index
        if type(methods) == "table" then
            if not methods.RegisterUnitEvent then
                methods.RegisterUnitEvent = function(self, event) return self:RegisterEvent(event) end
            end
            patch_scripts(methods)
            -- Register/UnregisterGUIDEvent(event, guid...): the event, unfiltered (see above);
            -- an event 1.12 lacks registers nothing rather than raising.
            methods.RegisterGUIDEvent = methods.RegisterGUIDEvent
                or function(self, event) pcall(self.RegisterEvent, self, event) end
            methods.UnregisterGUIDEvent = methods.UnregisterGUIDEvent
                or function(self, event) pcall(self.UnregisterEvent, self, event) end
            -- SetResizeBounds(minW, minH[, maxW, maxH]) over 1.12's SetMinResize/SetMaxResize.
            if not methods.SetResizeBounds and methods.SetMinResize then
                methods.SetResizeBounds = function(self, minW, minH, maxW, maxH)
                    self:SetMinResize(minW or 0, minH or 0)
                    if maxW and maxH and self.SetMaxResize then self:SetMaxResize(maxW, maxH) end
                end
            end
        end
        if ok and f and f.Hide then f:Hide() end
    end
end

-- C_Item.GetItemSetID(item): no item-set column reaches this half yet; nil is "not in a set".
C_Item.GetItemSetID = C_Item.GetItemSetID or function() return nil end

-- securecallfunction(f, ...): call f, its errors to the error handler; 1.12 has no taint.
if not securecallfunction then
    function securecallfunction(f, ...)
        return f(unpack(arg))
    end
end

-- Region helpers every later client's region has: SetSize/GetSize, on frames, textures and font
-- strings alike.
do
    local function add(methods)
        if type(methods) ~= "table" then return end
        methods.SetSize = methods.SetSize or function(self, w, h)
            self:SetWidth(w)
            self:SetHeight(h or w)
        end
        methods.GetSize = methods.GetSize or function(self)
            return self:GetWidth(), self:GetHeight()
        end
    end
    local host = CreateFrame("Frame")
    host:Hide()
    for _, kind in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
        "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel",
        "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap" }) do
        local ok, f = pcall(CreateFrame, kind)
        if ok and f then
            add(getmetatable(f) and getmetatable(f).__index)
            if f.Hide then f:Hide() end
        end
    end
    local tex = host:CreateTexture()
    add(getmetatable(tex) and getmetatable(tex).__index)
    local fs = host:CreateFontString()
    add(getmetatable(fs) and getmetatable(fs).__index)
end

-- The ClassicAPI table: the DLL's own copies, which addons read so another addon replacing a
-- global cannot change them.
ClassicAPI = ClassicAPI or {}
ClassicAPI.strsplit = ClassicAPI.strsplit or strsplit
