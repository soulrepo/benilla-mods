-- Frame:SetAttribute / GetAttribute, which later clients' frames carry and VuhDo and pfUI call.
-- Stored only: there are no secure templates behind them, so an attribute such as
-- type="spell" does not make a click cast. OnAttributeChanged fires as in later clients.

local store = setmetatable({}, { __mode = "k" })

local function SetAttribute(self, name, value)
    local t = store[self]
    if not t then t = {}; store[self] = t end
    t[name] = value
    -- 1.12 frames raise for a script name they lack, so ask under pcall.
    local ok, handler = pcall(self.GetScript, self, "OnAttributeChanged")
    if not ok then handler = nil end
    if handler then
        local saved = this
        this = self
        handler(self, name, value)
        this = saved
    end
end

local function GetAttribute(self, name)
    local t = store[self]
    return t and t[name]
end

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
        methods.GetAttribute = GetAttribute
    end
    if ok and frame and frame.Hide then frame:Hide() end
end
