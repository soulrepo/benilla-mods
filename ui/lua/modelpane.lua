-- PlayerModel's later methods (model/Subject.cpp, DisplayInfo.cpp, ItemDisplay.cpp, Animation.cpp,
-- Camera.cpp, KeepOnHide.cpp) and three of GameTooltip's (tooltip/AddTexture.cpp,
-- item/Tooltip.cpp, gameobject/Tooltip.cpp), over ui/modelpane.rs.

local function weak() return setmetatable({}, { __mode = "k" }) end
local function truthy(v) return v ~= nil and v ~= false end
local function number(v, usage)
    local n = tonumber(v)
    if not n then error(usage, 3) end
    return n
end

local panes = {}
for _, kind in ipairs({ "PlayerModel", "DressUpModel", "TabardModel" }) do
    local ok, f = pcall(CreateFrame, kind)
    if ok and f then
        f:Hide()
        panes[getmetatable(f).__index] = true
    end
end

local settings, doBlend, keeps = weak(), weak(), weak()

local function present(unit) return UnitExists(unit) and UnitIsVisible(unit) and true or false end

local function camera(self)
    local s = settings[self]
    if not s then
        s = { zoom = 0, scale = 1 }
        settings[self] = s
    end
    return s
end

local function apply(self)
    local s = camera(self)
    __classicapi_pane_camera(self, s.zoom, s.scale)
end

for m in pairs(panes) do
    local SetUnit = m.SetUnit
    m.SetUnit = function(self, unit, ...)
        SetUnit(self, unit, unpack(arg))
        return present(unit)
    end
    m.CanSetUnit = function(self, unit)
        if type(unit) ~= "string" and type(unit) ~= "number" then error("Usage: CanSetUnit(unit)", 2) end
        return present(unit)
    end
    m.GetDisplayInfo = function(self)
        local display = __classicapi_pane(self)
        if display ~= 0 then return display end
        return __classicapi_unit_display(self) or 0
    end
    m.SetCreature = function(self, creature, display)
        creature = number(creature, "Usage: SetCreature(creatureID [, displayID])")
        local own = creature >= 1 and __classicapi_creature_display(math.floor(creature))
        if not own then return end
        self:SetDisplayInfo(tonumber(display) or own)
    end

    m.SetAnimation = function(self, animation, variation)
        animation = number(animation, "Usage: SetAnimation(animation [, variation])")
        __classicapi_pane_rest(self, animation, math.floor(tonumber(variation) or 0))
    end
    m.FreezeAnimation = function(self, animation, variation, frame)
        local usage = "Usage: FreezeAnimation(animation, variation, frame)"
        animation, variation, frame = number(animation, usage), number(variation, usage), number(frame, usage)
        __classicapi_pane_rest(self, animation, math.floor(variation), frame)
    end
    m.SetDoBlend = function(self, on)
        doBlend[self] = truthy(on) or nil
        __classicapi_pane_set(self, "blend", truthy(on))
    end
    m.GetDoBlend = function(self) return doBlend[self] == true end
    m.HasAnimation = function(self, animation)
        return __classicapi_pane_has_anim(self, number(animation, "Usage: HasAnimation(animation)"))
    end

    -- The kit's effects stay until a new model comes; a one-shot's end with their first sequence.
    m.ApplySpellVisualKit = function(self, kit, oneShot)
        kit = number(kit, "Usage: ApplySpellVisualKit(spellVisualKitID [, oneShot])")
        local _, _, stands = __classicapi_pane(self)
        if stands and kit >= 1 then __classicapi_pane_kit(self, math.floor(kit), truthy(oneShot)) end
    end

    m.SetPortraitZoom = function(self, zoom)
        camera(self).zoom = number(zoom, "Usage: SetPortraitZoom(zoom)")
        apply(self)
    end
    m.SetCamDistanceScale = function(self, scale)
        scale = number(scale, "Usage: SetCamDistanceScale(scale)")
        if scale <= 0 then error("SetCamDistanceScale: Scale value must be greater than 0", 2) end
        camera(self).scale = math.max(scale, 0.1)
        apply(self)
    end
    m.RefreshCamera = function(self) apply(self) end

    m.SetKeepModelOnHide = function(self, on)
        keeps[self] = truthy(on) or nil
        __classicapi_pane_set(self, "keep", truthy(on))
    end
    m.GetKeepModelOnHide = function(self) return keeps[self] == true end
end

-- SetItem(itemID[, appearanceModID, itemVisualID]): the item's model, once its record is here; asked
-- for when it is not. The item's glow is not drawn.
local waiting = weak()
local loads = CreateFrame("Frame")
loads:RegisterEvent("GET_ITEM_INFO_RECEIVED")
loads:SetScript("OnEvent", function()
    for pane, id in pairs(waiting) do
        if id == arg1 and arg2 ~= false then
            waiting[pane] = nil
            __classicapi_pane_item(pane, id)
        end
    end
end)
for m in pairs(panes) do
    m.SetItem = function(self, item)
        item = math.floor(number(item, "Usage: SetItem(itemID [, appearanceModID, itemVisualID])"))
        waiting[self] = nil
        if item < 1 then return end
        if not __classicapi_item_record(item, true) then waiting[self] = item end
        __classicapi_pane_item(self, item)
    end
    for _, name in ipairs({ "SetUnit", "SetDisplayInfo", "SetModel", "ClearModel" }) do
        local before = m[name]
        if before then
            m[name] = function(self, ...)
                waiting[self] = nil
                return before(self, unpack(arg))
            end
        end
    end
end

-- ── GameTooltip ─────────────────────────────────────────────────────────────────────────────

local host = CreateFrame("GameTooltip")
host:Hide()
local tip = getmetatable(host).__index

-- AddTexture("texture") -> placed: at the start of the last line, one of the template's three.
function tip.AddTexture(self, texture)
    if type(texture) ~= "string" then error('Usage: GameTooltip:AddTexture("texture")', 2) end
    local name = self:GetName()
    if not name then return false end
    for i = 1, 3 do
        local t = getglobal(name .. "Texture" .. i)
        if t and not t:IsShown() then
            if not __classicapi_tip_texture(self, t, t:GetWidth()) then return false end
            t:SetTexture(texture)
            t:Show()
            return true
        end
    end
    return false
end

-- SetItemByGUID(guid): that item copy, as its full link shows it; nothing for one not here.
function tip.SetItemByGUID(self, guid)
    if type(guid) ~= "string" then error("Usage: GameTooltip:SetItemByGUID(itemGUID)", 2) end
    local loc = C_Item.GetItemLocation(guid)
    local link = loc and C_Item.GetItemLink(loc)
    local _, _, item = string.find(link or "", "|H(item:[^|]+)|h")
    if item then return self:SetHyperlink(item) end
end

-- GetGameObject() -> name, entry, GUID of the object under the mouse this tooltip shows.
function tip.GetGameObject(self)
    if type(self) ~= "table" then error("Usage: GameTooltip:GetGameObject()", 2) end
    local _, name, entry, guid = __classicapi_tip_object(self)
    if entry then return name, entry, guid end
end
function tip.HasGameObject(self)
    if type(self) ~= "table" then error("Usage: GameTooltip:HasGameObject()", 2) end
    return (__classicapi_tip_object(self))
end
