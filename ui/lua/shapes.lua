-- Lines, mask textures, nine slices and radial progress (texture/Line.cpp, Mask.cpp, Slice.cpp,
-- Radial.cpp). The arguments are checked and kept here; ui/shapes.rs and the core draw them.

local host = CreateFrame("Frame")
host:Hide()
local texture = getmetatable(host:CreateTexture()).__index

local function weak() return setmetatable({}, { __mode = "k" }) end
local function label(self) return (self.GetName and self:GetName()) or "<unnamed>" end
local function clamp01(v) return v < 0 and 0 or (v > 1 and 1 or v) end

-- ── A texture of another class: Line and MaskTexture ────────────────────────────────────────

local MASK_METHODS = { AddMaskTexture = true, RemoveMaskTexture = true, GetNumMaskTextures = true,
    GetMaskTexture = true }

-- The class's methods are the texture's, but for the ones on a list of masks, and its own. The
-- table is filled when the first is made, once every method is in place.
local function class(kind, own)
    local meta
    return function(region)
        if not meta then
            local stock = getmetatable(region)
            local methods = {}
            for k, v in pairs(texture) do
                if not MASK_METHODS[k] then methods[k] = v end
            end
            for k, v in pairs(own) do methods[k] = v end
            methods.GetObjectType = function() return kind end
            methods.IsObjectType = function(self, name)
                if type(name) == "string" and string.lower(name) == string.lower(kind) then return 1 end
                return texture.IsObjectType(self, name)
            end
            meta = {}
            for k, v in pairs(stock) do meta[k] = v end
            meta.__index = methods
        end
        setmetatable(region, meta)
    end
end

-- ── Masks ───────────────────────────────────────────────────────────────────────────────────

local is_mask = weak()
local mask_class = class("MaskTexture", {})
function __classicapi_as_mask(region)
    mask_class(region)
    is_mask[region] = true
    __classicapi_make_mask(region)
end

local masks = weak()
local function mask_arg(mask, method)
    if type(mask) ~= "table" or not is_mask[mask] then error("Usage: self:" .. method .. "(mask)", 3) end
    return mask
end
function texture.SetMask(self, file)
    if type(file) ~= "string" and type(file) ~= "number" then error("Usage: self:SetMask(file)", 2) end
    file = tostring(file)
    __classicapi_file_mask(self, file ~= "" and file or nil)
end
function texture.AddMaskTexture(self, mask)
    mask_arg(mask, "AddMaskTexture")
    local list = masks[self] or {}
    if table.getn(list) >= 3 then
        error(label(self) .. ":AddMaskTexture(): Texture already has the maximum number of mask textures (3)", 2)
    end
    for _, m in ipairs(list) do
        if m == mask then return end
    end
    table.insert(list, mask)
    masks[self] = list
    __classicapi_masks(self, list)
end
function texture.RemoveMaskTexture(self, mask)
    mask_arg(mask, "RemoveMaskTexture")
    local list = masks[self]
    for i = 1, list and table.getn(list) or 0 do
        if list[i] == mask then
            table.remove(list, i)
            __classicapi_masks(self, list)
            return
        end
    end
end
function texture.GetNumMaskTextures(self) return masks[self] and table.getn(masks[self]) or 0 end
function texture.GetMaskTexture(self, index)
    local usage = "Usage: local mask = self:GetMaskTexture(index)"
    if index == nil then error(usage, 2) end
    index = tonumber(index) or -1
    if index < 0 or index > 4294967295 then
        error("outside of expected range 0 to 4294967295 - " .. usage, 2)
    end
    return masks[self] and masks[self][math.floor(index)] or nil
end

-- ── Nine slices ─────────────────────────────────────────────────────────────────────────────

local slices = weak()
local function put_slice(self)
    local s = slices[self]
    if s then
        __classicapi_slice(self, s[1], s[2], s[3], s[4], s.mode == 1)
    else
        __classicapi_slice(self)
    end
end
local function slice_of(self)
    slices[self] = slices[self] or { 0, 0, 0, 0, mode = 0 }
    return slices[self]
end
function texture.SetTextureSliceMargins(self, left, top, right, bottom)
    local m = { tonumber(left) or -1, tonumber(top) or -1, tonumber(right) or -1, tonumber(bottom) or -1 }
    for i = 1, 4 do
        if not (m[i] >= 0 and m[i] <= 4294967295) then
            error("Usage: self:SetTextureSliceMargins(left, top, right, bottom)", 2)
        end
    end
    local s = slice_of(self)
    for i = 1, 4 do s[i] = math.floor(m[i]) end
    put_slice(self)
end
function texture.GetTextureSliceMargins(self)
    local s = slices[self]
    if s then return s[1], s[2], s[3], s[4] end
end
function texture.SetTextureSliceMode(self, mode)
    mode = tonumber(mode)
    if not mode or mode <= -1 or mode >= 2 then error("Usage: self:SetTextureSliceMode(sliceMode)", 2) end
    slice_of(self).mode = mode >= 1 and 1 or 0
    put_slice(self)
end
function texture.GetTextureSliceMode(self)
    if slices[self] then return slices[self].mode end
end
function texture.ClearTextureSlice(self)
    if slices[self] then
        slices[self] = nil
        put_slice(self)
    end
end
-- What an atlas brings: its own slice, or none.
function __classicapi_slice_atlas(self, slice)
    if slice then
        slices[self] = { slice[1], slice[2], slice[3], slice[4], mode = slice[5] }
        put_slice(self)
    else
        texture.ClearTextureSlice(self)
    end
end
Enum = Enum or {}
Enum.UITextureSliceMode = Enum.UITextureSliceMode or { Stretched = 0, Tiled = 1 }

-- ── Radial progress ─────────────────────────────────────────────────────────────────────────

local radials = weak()
local DEFAULTS = { percent = 1, start = 0, finish = 0, feather = 0, reverse = false }
local function put_radial(self)
    local r = radials[self]
    if r then
        __classicapi_radial(self, r.percent, r.start, r.finish, r.feather, r.reverse)
    else
        __classicapi_radial(self)
    end
end
local function radial_of(self)
    if not radials[self] then
        local r = {}
        for k, v in pairs(DEFAULTS) do r[k] = v end
        radials[self] = r
    end
    return radials[self]
end
function __classicapi_radial_on(self)
    radial_of(self)
    put_radial(self)
end
for name, field in pairs({ Percent = "percent", StartOffset = "start", EndOffset = "finish", Feather = "feather" }) do
    local field = field
    local setter = "SetRadialProgressBar" .. name
    local what = (name == "Percent" and "percent") or (name == "Feather" and "feather") or "offset"
    texture[setter] = function(self, value)
        value = tonumber(value)
        if not value then error("Usage: self:" .. setter .. "(" .. what .. ")", 2) end
        radial_of(self)[field] = clamp01(value)
        put_radial(self)
    end
    texture["GetRadialProgressBar" .. name] = function(self) return (radials[self] or DEFAULTS)[field] end
end
function texture.SetRadialProgressBarReverse(self, reverse)
    if type(reverse) ~= "boolean" and type(reverse) ~= "number" then
        error("Usage: self:SetRadialProgressBarReverse(reverse)", 2)
    end
    radial_of(self).reverse = reverse ~= false and reverse ~= 0
    put_radial(self)
end
function texture.GetRadialProgressBarReverse(self) return (radials[self] or DEFAULTS).reverse end
function texture.ClearRadialProgressBar(self)
    if radials[self] then
        radials[self] = nil
        put_radial(self)
    end
end

-- ── Lines ───────────────────────────────────────────────────────────────────────────────────

local POINTS = {}
for _, p in ipairs({ "TOPLEFT", "TOP", "TOPRIGHT", "LEFT", "CENTER", "RIGHT", "BOTTOMLEFT", "BOTTOM",
    "BOTTOMRIGHT" }) do
    POINTS[p] = true
end
local lines = weak()
local ANCHOR = { "TOPLEFT", "BOTTOMRIGHT" }
local SCREEN = {}

-- An end of the line. The line's own rect runs from one end to the other, so what is anchored to
-- it, and the redraw when an end moves, are the layout's.
function __classicapi_set_line_end(self, which, point, relative, x, y)
    point = string.upper(point)
    if not POINTS[point] then return end
    texture.SetPoint(self, ANCHOR[which], relative or WorldFrame or UIParent, point, x, y)
    lines[self][which] = { point, relative or SCREEN, x, y }
    __classicapi_line_end(self, which, point, relative, x, y)
end

local function set_end(which, method)
    local tag = method .. "()"
    return function(self, point, ...)
        local function fail(message) error(label(self) .. ":" .. tag .. ": " .. message, 3) end
        if type(point) ~= "string" and type(point) ~= "number" then
            fail("Arguments: (\"relativePoint\" [, region or nil] [, offsetX, offsetY])")
        end
        point = string.upper(tostring(point))
        if not POINTS[point] then fail("Unknown region point") end
        local relative, at = arg[1], 2
        if arg.n >= 1 and relative == nil then
            relative = nil
        elseif type(relative) == "string" then
            local found = getglobal(relative)
            if type(found) ~= "table" or not found.GetObjectType then
                fail("Couldn't find region named '" .. relative .. "'")
            end
            relative = found
        elseif type(relative) == "table" then
            if not relative.GetObjectType then fail("Attempt to find 'this' in non-framescript object") end
        else
            relative, at = self:GetParent(), 1
        end
        if relative == self then fail("Trying to anchor to itself") end
        local x, y = tonumber(arg[at]), tonumber(arg[at + 1])
        if not (x and y) then x, y = 0, 0 end
        __classicapi_set_line_end(self, which, point, relative, x, y)
    end
end
local function get_end(which)
    return function(self)
        local e = lines[self][which]
        if not e then return end
        return e[1], e[2] ~= SCREEN and e[2] or nil, e[3], e[4]
    end
end
local function thickness_arg(self, value, usage)
    value = tonumber(value)
    if not value then error(usage, 3) end
    return value
end

local line_class = class("Line", {
    SetStartPoint = set_end(1, "SetStartPoint"),
    SetEndPoint = set_end(2, "SetEndPoint"),
    GetStartPoint = get_end(1),
    GetEndPoint = get_end(2),
    ClearAllPoints = function(self)
        for which = 1, 2 do
            lines[self][which] = nil
            __classicapi_line_end(self, which)
        end
        texture.ClearAllPoints(self)
    end,
    SetThickness = function(self, value)
        value = thickness_arg(self, value, "Usage: self:SetThickness(thickness)")
        lines[self].thickness = value
        __classicapi_line(self, value)
    end,
    GetThickness = function(self) return lines[self].thickness end,
    SetHitRectThickness = function(self, value)
        lines[self].hit = thickness_arg(self, value, "Usage: self:SetHitRectThickness(thickness)")
    end,
    GetHitRectThickness = function(self) return lines[self].hit end,
    IsMouseOver = function(self)
        local x1, y1, x2, y2, scale = __classicapi_line_ends(self)
        if not x1 then return false end
        local px, py = GetCursorPosition()
        local dx, dy = x2 - x1, y2 - y1
        local len = math.sqrt(dx * dx + dy * dy)
        local tx, ty = 1, 0
        if len > 0 then tx, ty = dx / len, dy / len end
        local rx, ry = px - (x1 + x2) / 2, py - (y1 + y2) / 2
        local along, across = rx * tx + ry * ty, ry * tx - rx * ty
        local t = lines[self].thickness * scale + lines[self].hit
        return math.abs(along) <= (len + t) / 2 and math.abs(across) <= t / 2
    end,
})
function __classicapi_as_line(region)
    line_class(region)
    lines[region] = { thickness = 4, hit = 0 }
    __classicapi_line(region, 4)
end
-- Ends no anchor was given run corner to corner of the parent.
function __classicapi_line_defaults(region)
    local parent = region:GetParent()
    if not parent then return end
    for which = 1, 2 do
        if not lines[region][which] then
            __classicapi_set_line_end(region, which, ANCHOR[which], parent, 0, 0)
        end
    end
end

-- ── Frame:CreateLine and Frame:CreateMaskTexture ────────────────────────────────────────────

local LAYERS = { BACKGROUND = true, BORDER = true, ARTWORK = true, OVERLAY = true, HIGHLIGHT = true }
local LINE_USAGE = "Usage: local line = self:CreateLine([name, drawLayer, templateName, subLevel])"
local function create_line(self, name, layer, template, sub)
    if name ~= nil and type(name) ~= "string" and type(name) ~= "number" then error(LINE_USAGE, 2) end
    if layer ~= nil and not (type(layer) == "string" and LAYERS[string.upper(layer)]) then error(LINE_USAGE, 2) end
    if template ~= nil and type(template) ~= "string" and type(template) ~= "number" then error(LINE_USAGE, 2) end
    if sub ~= nil then
        sub = tonumber(sub)
        if not sub then error(LINE_USAGE, 2) end
        if sub < -128 or sub > 127 then
            error("outside of expected range -128 to 127 - " .. LINE_USAGE, 2)
        end
        if sub <= -9 or sub >= 8 then
            error(label(self) .. ":CreateLine(): Sublevel must be between -8 and 7", 2)
        end
    end
    local line = self:CreateTexture(name, layer, template)
    if not line then return end
    __classicapi_as_line(line)
    if template and template ~= "" then
        __classicapi_line_template(line, tostring(template))
        __classicapi_line_defaults(line)
    end
    return line
end
local function create_mask(self, name, layer, template, sub)
    if sub ~= nil then
        sub = math.floor(tonumber(sub) or 0)
        if sub < -8 or sub > 7 then error("Sublevel must be between -8 and 7", 2) end
    end
    local mask = self:CreateTexture(name, layer, template)
    if mask then __classicapi_as_mask(mask) end
    return mask
end
for _, kind in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider", "StatusBar",
    "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel", "DressUpModel", "TabardModel",
    "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap", "Cooldown" }) do
    local ok, f = pcall(CreateFrame, kind)
    local m = ok and f and getmetatable(f) and getmetatable(f).__index
    if type(m) == "table" then
        if f.Hide then f:Hide() end
        m.CreateLine, m.CreateMaskTexture = create_line, create_mask
    end
end

-- ── FontString: the fading reveal and the wrapped width ─────────────────────────────────────

local str = getmetatable(host:CreateFontString()).__index
local stockGradient = str.SetAlphaGradient
local GRADIENT = "Usage: local isWithinText = self:SetAlphaGradient(start, length)"
local function int_arg(v)
    if v == nil then error(GRADIENT, 3) end
    v = tonumber(v)
    if not (v and v >= -2147483648 and v <= 2147483647) then
        error("outside of expected range -2147483648 to 2147483647 - " .. GRADIENT, 3)
    end
    return v < 0 and math.ceil(v) or math.floor(v)
end
function str.SetAlphaGradient(self, start, length)
    start, length = int_arg(start), int_arg(length)
    if length < 1 then
        error(label(self) .. ":SetAlphaGradient(): length must be greater than 0", 2)
    end
    return stockGradient(self, start, length) and true or false
end
function str.GetAlphaGradient(self) return __classicapi_text_gradient(self) end
function str.ClearAlphaGradient(self) __classicapi_text_gradient(self, true) end
function str.GetWrappedWidth(self) return __classicapi_wrapped_width(self) end
