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

each(objects, function(m)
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
