-- Frame:SetAttribute / GetAttribute / SetAttributeNoHandler / ClearAttribute, which later
-- clients' frames carry and VuhDo and pfUI call, as ClassicAPI's frame/Attributes.cpp does them:
-- names are case-insensitive, OnAttributeChanged fires from SetAttribute, a `type*` attribute
-- makes the frame's click act on it (retail's SecureActionButton_OnClick: one verb per click from
-- the modifier- and button-qualified `type`, on the `unit` attribute), and a `unit` attribute
-- makes the frame's hover the mouseover unit.

local store = setmetatable({}, { __mode = "k" })

local function lower(name) return string.lower(tostring(name)) end

-- `type`, `typeN` (1-5) and any alt-/ctrl-/shift- prefixed form: the attributes the click reads.
local function IsTypeAttr(name)
    local p = name
    local again = true
    while again do
        again = false
        for _, m in ipairs({ "alt-", "ctrl-", "shift-" }) do
            if string.sub(p, 1, string.len(m)) == m then p = string.sub(p, string.len(m) + 1); again = true end
        end
    end
    if string.sub(p, 1, 4) ~= "type" then return false end
    p = string.sub(p, 5)
    return p == "" or (string.len(p) == 1 and p >= "1" and p <= "5")
end

local function raw(self, key)
    local t = store[self]
    return t and t[key]
end

-- prefix..name..suffix, then name..suffix, then name (ReadModAttr), as a string.
local function ReadModAttr(self, prefix, name, suffix)
    for _, key in ipairs({ prefix .. name .. suffix, name .. suffix, name }) do
        local v = raw(self, key)
        if type(v) == "string" or type(v) == "number" then return tostring(v) end
    end
end

local function ButtonSuffix(btn)
    if btn == "RightButton" then return "2" end
    if btn == "MiddleButton" then return "3" end
    if btn == "Button4" then return "4" end
    if btn == "Button5" then return "5" end
    return "1"
end

local function ModifierPrefix()
    local p = ""
    if IsAltKeyDown() then p = p .. "alt-" end
    if IsControlKeyDown() then p = p .. "ctrl-" end
    if IsShiftKeyDown() then p = p .. "shift-" end
    return p
end

local function call(name, a, b)
    local f = getglobal(name)
    if type(f) == "function" then f(a, b) return true end
end

-- The verb on `unit`; whether it owned the click (else the frame's own OnClick runs).
local function DispatchVerb(self, prefix, suffix, verb, unit, button)
    verb = string.lower(verb)
    if verb == "target" then
        if not unit then return false end
        if string.lower(unit) == "none" then call("ClearTarget") return true end
        if SpellIsTargeting() then SpellTargetUnit(unit)
        elseif CursorHasItem() then DropItemOnUnit(unit)
        else TargetUnit(unit) end
        return true
    elseif verb == "assist" then
        if not unit then return false end
        AssistUnit(unit)
        return true
    elseif verb == "focus" then
        if not unit then return false end
        call("FocusUnit", unit)
        return true
    elseif verb == "spell" then
        local spell = ReadModAttr(self, prefix, "spell", suffix)
        if not spell then return false end
        local id = tonumber(spell)
        if unit and string.lower(unit) == "cursor" then
            if id then CastSpellByID(id, "cursor") else CastSpellByName(spell, "click") end
        elseif id then
            CastSpellByID(id, unit)
        elseif unit then
            CastSpellByName(spell, unit)
        else
            CastSpellByName(spell)
        end
        return true
    elseif verb == "item" then
        local item = ReadModAttr(self, prefix, "item", suffix)
        if item then
            local _, _, bag, slot = string.find(item, "^%s*(%-?%d+)%s+(%-?%d+)%s*$")
            if bag then UseContainerItem(tonumber(bag), tonumber(slot))
            else C_Item.UseItemByName(item, unit) end
            return true
        end
        local bag, slot = tonumber(ReadModAttr(self, prefix, "bag", suffix) or ""), tonumber(ReadModAttr(self, prefix, "slot", suffix) or "")
        if bag and slot then UseContainerItem(bag, slot) return true end
        return false
    elseif verb == "macro" then
        local prev = unit and UnitExists("target") and UnitGUID and UnitGUID("target")
        if unit then TargetUnit(unit) end
        local handled = false
        local text = ReadModAttr(self, prefix, "macrotext", suffix)
        if text then
            RunMacroText(text, button)
            handled = true
        else
            local m = ReadModAttr(self, prefix, "macro", suffix)
            if m then handled = __classicapi_macros.saved(m, button) end
        end
        if unit then
            if prev then TargetUnit(prev) else ClearTarget() end
        end
        return handled
    elseif verb == "stop" or verb == "stopcasting" then
        SpellStopCasting()
        return true
    elseif verb == "action" then
        local slot = tonumber(ReadModAttr(self, prefix, "action", suffix) or "")
        if not slot then return false end
        UseAction(slot)
        return true
    elseif verb == "pet" then
        local index = tonumber(ReadModAttr(self, prefix, "action", suffix) or "")
        if not index then return false end
        CastPetAction(index)
        return true
    elseif verb == "click" then
        for _, key in ipairs({ prefix .. "clickbutton" .. suffix, "clickbutton" .. suffix, "clickbutton" }) do
            local d = raw(self, key)
            if d ~= nil then
                if type(d) == "table" and type(d.Click) == "function" then d:Click(button) return true end
                return false
            end
        end
        return false
    elseif verb == "menu" or verb == "togglemenu" then
        if SpellIsTargeting() then SpellStopTargeting() return true end
        if not unit then return false end
        call("ClassicAPI_ToggleUnitMenu", unit)
        return true
    end
    local f = rawget(self, verb)
    if type(f) == "function" then f(self, unit, button) return true end
    return false
end

-- The chained OnClick (OnClick_c): resolve one verb, perform it; the old handler only when no
-- verb owned the click.
local wired = setmetatable({}, { __mode = "k" })
local function WireOnClick(self)
    local ok, old = pcall(self.GetScript, self, "OnClick")
    if not ok then return end
    if old and wired[old] then return end
    local frame = self
    local handler
    handler = function()
        local btn = arg1 or "LeftButton"
        local suffix = ButtonSuffix(btn)
        local prefix = ModifierPrefix()
        local handled = false
        local verb = ReadModAttr(frame, prefix, "type", suffix)
        if verb then
            local unit = ReadModAttr(frame, prefix, "unit", suffix)
            handled = DispatchVerb(frame, prefix, suffix, verb, unit, btn)
        end
        if not handled and old then old() end
    end
    wired[handler] = true
    pcall(self.SetScript, self, "OnClick", handler)
end

-- The frames whose `unit` makes their hover the mouseover (`g_unitFrames`), mouse enabled.
local unitFrames = setmetatable({}, { __mode = "k" })
local poll

local function DoSet(self, name, value, fire)
    local lname = lower(name)
    local t = store[self]
    if not t then t = {}; store[self] = t end
    t[lname] = value
    if lname == "unit" then
        if type(value) == "string" then
            if not unitFrames[self] then
                unitFrames[self] = true
                if self.EnableMouse then pcall(self.EnableMouse, self, true) end
                if poll then poll:Show() end
            end
        else
            unitFrames[self] = nil
            if poll and next(unitFrames) == nil then poll:Hide() end
        end
    elseif IsTypeAttr(lname) and type(value) == "string" then
        WireOnClick(self)
    end
    if not fire then return end
    -- 1.12 frames raise for a script name they lack, so ask under pcall.
    local ok, handler = pcall(self.GetScript, self, "OnAttributeChanged")
    if not ok then handler = nil end
    if handler then
        local saved, s1, s2 = this, arg1, arg2
        this, arg1, arg2 = self, lname, value
        handler(self, lname, value)
        this, arg1, arg2 = saved, s1, s2
    end
end

local function SetAttribute(self, name, value)
    if type(name) ~= "string" and type(name) ~= "number" then
        error('Usage: ' .. (self.GetName and self:GetName() or "frame") .. ':SetAttribute("name", value)', 2)
    end
    DoSet(self, name, value, true)
end

local function SetAttributeNoHandler(self, name, value)
    if type(name) ~= "string" and type(name) ~= "number" then
        error('Usage: ' .. (self.GetName and self:GetName() or "frame") .. ':SetAttributeNoHandler("name", value)', 2)
    end
    DoSet(self, name, value, false)
end

local function ClearAttribute(self, name)
    local existed = raw(self, lower(name)) ~= nil
    DoSet(self, name, nil, false)
    return existed
end

-- GetAttribute(name), or GetAttribute(prefix, name, suffix) with the wildcard precedence.
local function GetAttribute(self, a, b, c)
    if b ~= nil then
        local pfx, sfx = type(a) == "string" and a or "", type(c) == "string" and c or ""
        local nm = lower(b)
        for _, key in ipairs({ lower(pfx) .. nm .. lower(sfx), "*" .. nm .. lower(sfx), lower(pfx) .. nm .. "*", "*" .. nm .. "*", nm }) do
            local v = raw(self, key)
            if v ~= nil then return v end
        end
        return nil
    end
    return raw(self, lower(a))
end

-- The hovered frame's unit as the mouseover (MouseoverTick): the mouse focus's
-- SecureButton_GetModifiedUnit, handed to the mouseover setter on a change of our own value.
local lastSet
poll = CreateFrame("Frame")
poll:Hide()
poll:SetScript("OnUpdate", function()
    if next(unitFrames) == nil then
        if lastSet ~= nil then
            lastSet = nil
            if SetMouseoverUnit then SetMouseoverUnit(nil) end
        end
        poll:Hide()
        return
    end
    local focus = GetMouseFocus and GetMouseFocus()
    local token
    if focus and unitFrames[focus] and SecureButton_GetModifiedUnit then
        local ok, u = pcall(SecureButton_GetModifiedUnit, focus)
        if ok and type(u) == "string" then token = u end
    end
    local guid = token and UnitExists(token) and (UnitGUID and UnitGUID(token)) or nil
    if guid ~= lastSet then
        lastSet = guid
        if SetMouseoverUnit then SetMouseoverUnit(guid and token or nil) end
    end
end)

local KINDS = {
    "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider", "StatusBar",
    "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel", "DressUpModel",
    "TabardModel", "ColorSelect", "SimpleHTML", "GameTooltip", "Minimap",
}

for _, kind in ipairs(KINDS) do
    local ok, frame = pcall(CreateFrame, kind)
    local mt = ok and frame and getmetatable(frame)
    local methods = mt and mt.__index
    if type(methods) == "table" and not methods.SetAttribute then
        methods.SetAttribute = SetAttribute
        methods.SetAttributeNoHandler = SetAttributeNoHandler
        methods.ClearAttribute = ClearAttribute
        methods.GetAttribute = GetAttribute
    end
    if ok and frame and frame.Hide then frame:Hide() end
end
