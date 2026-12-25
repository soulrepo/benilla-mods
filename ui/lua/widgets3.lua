-- More of the later clients' widget methods (the native half is ui/widgets3.rs): parent keys and
-- debug names, the parent's alpha ignored, keyboard input passed on, links switched off, the
-- highlight lock, the events a frame hears and a slider's drag.

local host = CreateFrame("Frame")
host:Hide()

local KINDS = { "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider", "StatusBar",
    "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel", "DressUpModel", "TabardModel",
    "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap", "Cooldown" }
local frames, by_kind = {}, {}
for _, kind in ipairs(KINDS) do
    local ok, f = pcall(CreateFrame, kind)
    local m = ok and f and getmetatable(f) and getmetatable(f).__index
    if type(m) == "table" then
        if f.Hide then f:Hide() end
        by_kind[kind] = m
        table.insert(frames, m)
    end
end
local texture = getmetatable(host:CreateTexture()).__index
local fontstring = getmetatable(host:CreateFontString()).__index

local function each(list, add)
    for _, m in ipairs(list) do add(m) end
end
local objects = { texture, fontstring }
each(frames, function(m) table.insert(objects, m) end)

local function label(self)
    return (self.GetName and self:GetName()) or "<unnamed>"
end
-- Game::Lua::Arg::Bool: a boolean, or a number other than 0; anything else is the usage error.
local function bool_arg(v, usage, default)
    if v == nil and default ~= nil then return default end
    if type(v) == "boolean" then return v end
    if type(v) == "number" then return v ~= 0 end
    error(usage, 3)
end
-- Game::Lua::ToFlag: absent is the default, false and 0 are off.
local function flag(v, default)
    if v == nil then return default or false end
    return not (v == false or v == 0)
end

-- frame/ParentKey.cpp: the key is looked up in the parent's table, a capitalized one first.
local function find_key(object)
    local parent = object:GetParent()
    if not parent then return nil end
    local key
    for k, v in pairs(parent) do
        if type(k) == "string" and type(v) == "table" and rawequal(v, object) then
            if not key or (string.find(k, "^[A-Z]") and not string.find(key, "^[A-Z]")) then key = k end
        end
    end
    return key
end
local function clear_keys(object)
    local parent = object:GetParent()
    if not parent then return end
    local key = find_key(object)
    while key do
        parent[key] = nil
        key = find_key(object)
    end
end
-- frame/DebugName.cpp
local function debug_name(object, prefer_key)
    local name = object.GetName and object:GetName()
    local parent = object:GetParent()
    if name and (not prefer_key or not parent) then return name end
    local key = find_key(object)
    local own = key or string.gsub(string.gsub(tostring(object), "^.-:%s*", ""), "^0x0*", "")
    if not parent then return own end
    local above = debug_name(parent, prefer_key)
    if above == "" then return "" end
    if not key and name then return above .. ", " .. name end
    return above .. "." .. own
end

__classicapi_parent_keys = {}
local function keyed(m)
    m.GetParentKey = function(self) return find_key(self) end
    m.SetParentKey = function(self, key, clear)
        if type(key) ~= "string" and type(key) ~= "number" then
            error("Usage: self:SetParentKey(parentKey [, clearOtherKeys])", 2)
        end
        key = tostring(key)
        if clear then clear_keys(self) end
        local parent = self:GetParent()
        if key ~= "" and parent then parent[key] = self end
    end
    m.ClearParentKey = function(self) clear_keys(self) end
    m.GetDebugName = function(self, prefer_key) return debug_name(self, prefer_key and true or false) end
end
keyed(__classicapi_parent_keys)
each(objects, function(m)
    keyed(m)
    m.SetIgnoreParentAlpha = function(self, ignore)
        __classicapi_ignore_alpha(self, bool_arg(ignore, "Usage: self:SetIgnoreParentAlpha(ignore)"))
    end
    m.IsIgnoringParentAlpha = function(self) return __classicapi_ignore_alpha(self) end
end)

local locked = setmetatable({}, { __mode = "k" })
each(frames, function(m)
    m.GetEffectiveAlpha = function(self) return __classicapi_drawn_alpha(self) end
    m.SetPropagateKeyboardInput = function(self, on) __classicapi_propagate_keys(self, flag(on)) end
    m.GetPropagateKeyboardInput = function(self) return __classicapi_propagate_keys(self) end
    m.IsEventRegistered = function(self, event)
        if type(event) ~= "string" and type(event) ~= "number" then
            error("Usage: local isRegistered, (units)* = self:IsEventRegistered(eventName)", 2)
        end
        return __classicapi_event_registered(self, tostring(event))
    end
    -- frame/HighlightLock.cpp, over a Button's own lock.
    local lock, unlock = m.LockHighlight, m.UnlockHighlight
    local function set(self, on)
        locked[self] = on or nil
        if on then
            if lock then lock(self) end
        elseif unlock then
            unlock(self)
        end
    end
    m.LockHighlight = function(self) set(self, true) end
    m.UnlockHighlight = function(self) set(self, false) end
    m.SetHighlightLocked = function(self, on)
        set(self, bool_arg(on, "Usage: self:SetHighlightLocked(locked)"))
    end
    m.IsHighlightLocked = function(self) return locked[self] or false end
end)

-- frame/HyperlinksEnabled.cpp
for _, kind in ipairs({ "ScrollingMessageFrame", "SimpleHTML" }) do
    local m = by_kind[kind]
    if m then
        m.SetHyperlinksEnabled = function(self, on) __classicapi_links_off(self, not flag(on, true)) end
        m.GetHyperlinksEnabled = function(self) return not __classicapi_links_off(self) end
    end
end

-- slider/Value.cpp
by_kind.Slider.IsDraggingThumb = function(self) return __classicapi_dragging_thumb(self) end

-- slider/Value.cpp: the step a drag obeys, and paging beside the thumb.
do
    local m, free, pages = by_kind.Slider, setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })
    m.SetObeyStepOnDrag = function(self, on)
        if on == nil then error("Usage: " .. label(self) .. ":SetObeyStepOnDrag(obeyStepOnDrag)", 2) end
        free[self] = (not on) or nil
        __classicapi_slider(self, free[self] or false, pages[self] or 0)
    end
    m.GetObeyStepOnDrag = function(self) return not free[self] end
    m.SetStepsPerPage = function(self, n)
        n = tonumber(n)
        if not n or n <= -2147483649 or n >= 2147483648 then
            error("Usage: " .. label(self) .. ":SetStepsPerPage(stepsPerPage)", 2)
        end
        -- kept in a signed byte
        n = math.mod(n < 0 and math.ceil(n) or math.floor(n), 256)
        if n > 127 then n = n - 256 elseif n < -128 then n = n + 256 end
        pages[self] = n
        __classicapi_slider(self, free[self] or false, n)
    end
    m.GetStepsPerPage = function(self) return pages[self] or 0 end
end

-- editbox/ReadOnly.cpp and editbox/Methods.cpp
do
    local m = by_kind.EditBox
    m.SetReadOnly = function(self, on) __classicapi_read_only(self, on and true or false) end
    m.IsReadOnly = function(self) return __classicapi_read_only(self) end
    m.SetHighlightColor = function(self, r, g, b, a)
        r, g, b = tonumber(r), tonumber(g), tonumber(b)
        if not (r and g and b) then error("Usage: EditBox:SetHighlightColor(r, g, b [, a])", 2) end
        local function byte(v)
            return math.floor(math.max(0, math.min(1, v)) * 255)
        end
        __classicapi_highlight_color(self, byte(r), byte(g), byte(b), byte(tonumber(a) or 1))
    end
    m.GetHighlightColor = function(self) return __classicapi_highlight_color(self) end
end

-- scrollingmessageframe/InsertMode.cpp, MessageInfo.cpp, DisplayRefreshed.cpp
do
    local m = by_kind.ScrollingMessageFrame
    local callbacks, dirty = setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })
    local ticker
    local function mark(self)
        if callbacks[self] then dirty[self] = true ticker:Show() end
    end
    m.SetInsertMode = function(self, mode)
        mode = tonumber(mode)
        if mode ~= 1 and mode ~= 2 then
            error("Usage: " .. label(self) .. ":SetInsertMode(insertMode)", 2)
        end
        if (mode == 1) == __classicapi_insert_top(self) then return end
        __classicapi_insert_top(self, mode == 1)
        mark(self)
    end
    m.GetInsertMode = function(self) return __classicapi_insert_top(self) and 1 or 2 end
    m.RemoveMessagesByPredicate = function(self, predicate)
        if type(predicate) ~= "function" then
            error("Usage: " .. label(self) .. ":RemoveMessagesByPredicate(predicate)", 2)
        end
        local gone, any = {}, false
        for i = 1, self:GetNumMessages() do
            local ok, take = pcall(predicate, self:GetMessageInfo(i))
            if not ok then
                geterrorhandler()(take)
            elseif take then
                gone[i], any = true, true
            end
        end
        if any then __classicapi_remove_messages(self, gone) mark(self) end
    end
    m.AddOnDisplayRefreshedCallback = function(self, callback)
        if type(callback) ~= "function" then
            error("Usage: " .. label(self) .. ":AddOnDisplayRefreshedCallback(callback)", 2)
        end
        if not ticker then
            ticker = CreateFrame("Frame")
            ticker:Hide()
            ticker:SetScript("OnUpdate", function()
                local waiting = false
                for frame in pairs(dirty) do
                    if frame:IsVisible() then
                        for _, f in ipairs(callbacks[frame]) do
                            local ok, err = pcall(f, frame)
                            if not ok then geterrorhandler()(err) end
                        end
                        dirty[frame] = nil
                    else
                        waiting = true
                    end
                end
                if not waiting then ticker:Hide() end
            end)
        end
        if not callbacks[self] then
            callbacks[self] = {}
            -- What lays the lines out again marks the display, on a frame that has a callback.
            for _, name in ipairs({ "AddMessage", "BackFillMessage", "Clear", "ScrollUp", "ScrollDown",
                "PageUp", "PageDown", "ScrollToTop", "ScrollToBottom", "SetScrollFromBottom",
                "SetScrollOffset", "ScrollByAmount", "UpdateColorByID", "SetMaxLines" }) do
                local stock = m[name]
                if stock and not rawget(self, name) then
                    rawset(self, name, function(self, ...)
                        local a, b = stock(self, unpack(arg))
                        mark(self)
                        return a, b
                    end)
                end
            end
        end
        table.insert(callbacks[self], callback)
    end
end

-- tooltip/Layout.cpp, talent/Tooltip.cpp, spell/Tooltip.cpp
do
    local m = by_kind.GameTooltip
    m.GetMinimumWidth = function(self)
        local width = __classicapi_tooltip_sizes(self)
        return width, nil
    end
    m.GetPadding = function(self)
        local _, padding = __classicapi_tooltip_sizes(self)
        return padding
    end
    m.SetTalentByID = function(self, id)
        id = tonumber(id)
        if not id then error("Usage: GameTooltip:SetTalentByID(talentID)", 2) end
        id = math.floor(id)
        if id <= 0 then return end
        for tab = 1, GetNumTalentTabs() or 0 do
            for index = 1, GetNumTalents(tab) or 0 do
                if __classicapi_talent(tab, index) == id then return self:SetTalent(tab, index) end
            end
        end
        -- Another class's: its first rank's spell.
        for class = 1, 11 do
            for tab = 1, 3 do
                local index = 1
                local found, spell = __classicapi_talent_row(class, tab, index)
                while found do
                    if found == id then
                        if spell and spell > 0 then __classicapi_spell_tooltip(self, spell, false, true) end
                        return
                    end
                    index = index + 1
                    found, spell = __classicapi_talent_row(class, tab, index)
                end
            end
        end
    end
    -- The spell's lines under the ones already there.
    local scan
    m.AddSpellByID = function(self, id, is_pet, subtext)
        id = tonumber(id)
        if not id or id < 0 then error("Invalid spell ID in " .. label(self) .. ":SetSpellByID", 2) end
        if not scan then
            scan = CreateFrame("GameTooltip", "ClassicAPISpellAppend", nil, "GameTooltipTemplate")
        end
        scan:SetOwner(WorldFrame, "ANCHOR_NONE")
        __classicapi_spell_tooltip(scan, math.floor(id), flag(is_pet), flag(subtext))
        local n = scan:NumLines() or 0
        for i = 1, n do
            local l, r = getglobal("ClassicAPISpellAppendTextLeft" .. i), getglobal("ClassicAPISpellAppendTextRight" .. i)
            local lr, lg, lb = l:GetTextColor()
            if r and r:IsShown() and r:GetText() then
                local rr, rg, rb = r:GetTextColor()
                self:AddDoubleLine(l:GetText(), r:GetText(), lr, lg, lb, rr, rg, rb)
            else
                self:AddLine(l:GetText(), lr, lg, lb, 1)
            end
        end
        scan:Hide()
        return n > 0 and 1 or nil
    end
end

-- statusbar/Display.cpp: a bar eases to its value (ExponentialEaseOut, 1), or follows a duration
-- with the time gone (0) or left (1).
do
    local m = by_kind.StatusBar
    local EASE_RATE, SNAP = 18, 0.001
    local bars, ticker = setmetatable({}, { __mode = "k" }), nil
    local set_value, set_range = m.SetValue, m.SetMinMaxValues
    local function timer_share(s)
        if s.timer:IsZero() then return 0 end
        if s.direction == 1 then return s.timer:GetRemainingPercent() end
        return s.timer:GetElapsedPercent()
    end
    local function value_share(bar)
        local min, max = bar:GetMinMaxValues()
        if max <= min then return 0 end
        return math.max(0, math.min(1, (bar:GetValue() - min) / (max - min)))
    end
    local function target(bar, s) return s.timer and timer_share(s) or value_share(bar) end
    local function drawn(bar) return bars[bar] and bars[bar].shown or value_share(bar) end
    local function settle(bar, s)
        if s.timer or s.easing then
            __classicapi_bar_shown(bar, s.shown)
        else
            bars[bar] = nil
            __classicapi_bar_shown(bar)
        end
    end
    local function run()
        if not ticker then
            ticker = CreateFrame("Frame")
            ticker:SetScript("OnUpdate", function()
                for bar, s in pairs(bars) do
                    if bar:IsVisible() then
                        local to = target(bar, s)
                        local shown = to
                        if s.easing then
                            local gap = to - s.shown
                            if math.abs(gap) < SNAP then
                                s.easing = false
                            else
                                shown = to - math.exp(-(EASE_RATE * arg1)) * gap
                            end
                        end
                        if shown ~= s.shown or not (s.easing or s.timer) then
                            s.shown = shown
                            settle(bar, s)
                        end
                    end
                end
                if not next(bars) then ticker:Hide() end
            end)
        end
        ticker:Show()
    end
    local function ease(bar, how, from)
        local s = bars[bar]
        if how == 1 then
            s = s or {}
            bars[bar] = s
            s.easing, s.shown = true, from
            settle(bar, s)
            run()
        elseif s then
            s.easing = false
            s.shown = target(bar, s)
            settle(bar, s)
        end
    end
    m.SetValue = function(self, value, how)
        local s = bars[self]
        if not s and how ~= 1 then return set_value(self, value) end
        if s and s.timer then
            if not tonumber(value) then return set_value(self, value) end
            return
        end
        local from = drawn(self)
        set_value(self, value)
        ease(self, how, from)
    end
    m.SetMinMaxValues = function(self, min, max, how)
        if not bars[self] and how ~= 1 then return set_range(self, min, max) end
        local from = drawn(self)
        local a, b = self:GetMinMaxValues()
        set_range(self, min, max)
        local c, d = self:GetMinMaxValues()
        if a ~= c or b ~= d then ease(self, how, from) end
    end
    m.GetInterpolatedValue = function(self)
        local s = bars[self]
        if s and s.easing then
            local min, max = self:GetMinMaxValues()
            return min + s.shown * (max - min)
        end
        return self:GetValue()
    end
    m.IsInterpolating = function(self) return bars[self] and bars[self].easing or false end
    m.SetToTargetValue = function(self)
        if bars[self] and bars[self].easing then ease(self, 0, 0) end
    end
    m.SetTimerDuration = function(self, duration, how, direction)
        if type(duration) ~= "table" or not duration.GetRemainingPercent or (how or 0) ~= 0 and how ~= 1
            or (direction or 0) ~= 0 and direction ~= 1 then
            error("Usage: " .. label(self) .. ":SetTimerDuration(duration [, interpolation [, direction]])", 2)
        end
        local from = drawn(self)
        set_range(self, 0, 0)
        set_value(self, 0)
        local s = bars[self] or {}
        bars[self] = s
        s.timer, s.direction = duration, direction or 0
        s.shown = timer_share(s)
        ease(self, how or 0, from)
        run()
    end
    m.ClearTimerDuration = function(self)
        local s = bars[self]
        if s and s.timer then
            s.timer = nil
            settle(self, s)
        end
    end
    m.GetTimerDuration = function(self) return bars[self] and bars[self].timer or nil end
end
