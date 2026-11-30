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

-- Frame:RegisterUnitEvent(event, unit...): registers the event. Approximate: the unit filter is
-- not applied, so the handler also hears other units (handlers mostly check arg1 anyway).
do
    local KINDS = { "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
        "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel",
        "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap" }
    for _, kind in ipairs(KINDS) do
        local ok, f = pcall(CreateFrame, kind)
        local methods = ok and f and getmetatable(f) and getmetatable(f).__index
        if type(methods) == "table" and not methods.RegisterUnitEvent then
            methods.RegisterUnitEvent = function(self, event) return self:RegisterEvent(event) end
        end
        if ok and f and f.Hide then f:Hide() end
    end
end

-- The ClassicAPI table: the DLL's own copies, which addons read so another addon replacing a
-- global cannot change them.
ClassicAPI = ClassicAPI or {}
ClassicAPI.strsplit = ClassicAPI.strsplit or strsplit
