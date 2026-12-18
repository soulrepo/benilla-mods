-- The dressing room's per-slot surface (model/DressUp.cpp): UndressSlot, GetItemTransmogInfo and
-- the OnDressModel script, over the core's three verbs (Dress, Undress, TryOn).
--
-- The pane's worn items are kept here by inventory slot: the player's visible items when the
-- pane is built (a hidden helm or cloak left off), then each slot a try-on fills. UndressSlot
-- takes one slot off: the core composes the look from its verbs, so it undresses and tries the
-- rest back on. OnDressModel runs with no arguments after each slot step, as 3.80.2's does
-- (DressUpModel script 0x30): once per slot a verb clears or fills.
--
-- Deviation: a one-hander tried on beside one goes to the main hand here, where the core may
-- put it in the off hand under dual wield; the look is the core's either way.

Constants = Constants or {}
Constants.Transmog = Constants.Transmog or
    { NoTransmogID = 0, MainHandTransmogIsIndividualWeapon = -1, MainHandTransmogIsPairedWeapon = 0 }

local SLOTS = { 1, 3, 4, 5, 6, 7, 8, 9, 10, 15, 16, 17, 18, 19 }
local BY_LOC = {
    INVTYPE_HEAD = 1, INVTYPE_SHOULDER = 3, INVTYPE_BODY = 4, INVTYPE_CHEST = 5, INVTYPE_ROBE = 5,
    INVTYPE_WAIST = 6, INVTYPE_LEGS = 7, INVTYPE_FEET = 8, INVTYPE_WRIST = 9, INVTYPE_HAND = 10,
    INVTYPE_CLOAK = 15, INVTYPE_WEAPON = 16, INVTYPE_2HWEAPON = 16, INVTYPE_WEAPONMAINHAND = 16,
    INVTYPE_SHIELD = 17, INVTYPE_WEAPONOFFHAND = 17, INVTYPE_HOLDABLE = 17, INVTYPE_RANGED = 18,
    INVTYPE_RANGEDRIGHT = 18, INVTYPE_THROWN = 18, INVTYPE_TABARD = 19,
}

local worn = setmetatable({}, { __mode = "k" })   -- pane -> { [slot] = itemID }

local function item_id(item)
    if type(item) == "number" then return item end
    if type(item) == "string" then
        local id = tonumber(item) or tonumber(string.match(item, "item:(%d+)") or "")
        return id
    end
end

local function dressed(pane)
    local h = __classicapi_tooltip_script and __classicapi_tooltip_script(pane, "OnDressModel")
    if type(h) ~= "function" then return end
    local saved = this
    this = pane
    local ok, err = pcall(h, pane)
    this = saved
    if not ok and geterrorhandler then geterrorhandler()(err) end
end

-- The player's look, as the core's Dress builds it.
local function from_player()
    local t = {}
    for _, slot in ipairs(SLOTS) do
        local hidden = (slot == 1 and not ShowingHelm()) or (slot == 15 and not ShowingCloak())
        local link = not hidden and GetInventoryItemLink("player", slot)
        t[slot] = link and item_id(link) or nil
    end
    return t
end

local function steps(pane, was, now)
    for _, slot in ipairs(SLOTS) do
        if was[slot] ~= now[slot] then dressed(pane) end
    end
end

local host = CreateFrame("DressUpModel")
host:Hide()
local m = getmetatable(host).__index
local stock = { Dress = m.Dress, Undress = m.Undress, TryOn = m.TryOn, SetUnit = m.SetUnit,
    RefreshUnit = m.RefreshUnit }

local function rebuilt(self)
    local was = worn[self] or {}
    local now = from_player()
    worn[self] = now
    steps(self, was, now)
end

m.Dress = function(self, ...)
    local r = stock.Dress(self, unpack(arg))
    rebuilt(self)
    return r
end
if stock.SetUnit then
    m.SetUnit = function(self, ...)
        local r = stock.SetUnit(self, unpack(arg))
        rebuilt(self)
        return r
    end
end
if stock.RefreshUnit then
    m.RefreshUnit = function(self, ...)
        local r = stock.RefreshUnit(self, unpack(arg))
        rebuilt(self)
        return r
    end
end
m.Undress = function(self, ...)
    local r = stock.Undress(self, unpack(arg))
    local was = worn[self] or {}
    worn[self] = {}
    steps(self, was, {})
    return r
end
m.TryOn = function(self, item, ...)
    local r = stock.TryOn(self, item, unpack(arg))
    local id = item_id(item)
    local loc
    if id then _, _, _, loc = C_Item.GetItemInfoInstant(id) end
    local slot = loc and BY_LOC[loc]
    if slot then
        local t = worn[self] or {}
        worn[self] = t
        if loc == "INVTYPE_2HWEAPON" and t[17] then
            t[17] = nil
            dressed(self)
        end
        if t[slot] ~= id then
            t[slot] = id
            dressed(self)
        end
    end
    return r
end

-- UndressSlot(slot): that slot off, the rest kept.
m.UndressSlot = function(self, slot)
    slot = tonumber(slot)
    if not slot then error("Usage: " .. (self:GetName() or "DressUpModel") .. ":UndressSlot(inventorySlot)", 2) end
    local t = worn[self] or from_player()
    if not t[slot] then worn[self] = t return end
    local keep = {}
    for s, id in pairs(t) do if s ~= slot then keep[s] = id end end
    stock.Undress(self)
    -- The main hand first, so the off hand lands beside it.
    for _, s in ipairs(SLOTS) do
        if keep[s] then stock.TryOn(self, keep[s]) end
    end
    worn[self] = keep
    dressed(self)
end

-- GetItemTransmogInfo(slot): what the pane wears there, the item as the appearance.
m.GetItemTransmogInfo = function(self, slot)
    slot = tonumber(slot)
    if not slot then error("Usage: " .. (self:GetName() or "DressUpModel") .. ":GetItemTransmogInfo(inventorySlot)", 2) end
    if slot < 1 or slot > 19 then return nil end
    local t = worn[self] or from_player()
    worn[self] = t
    local info = { appearanceID = t[slot] or 0, secondaryAppearanceID = 0, illusionID = 0 }
    if ItemTransmogInfoMixin then setmetatable(info, { __index = ItemTransmogInfoMixin }) end
    return info
end
m.GetItemTransmogInfoList = function(self)
    local list = {}
    for slot = 1, 19 do list[slot] = self:GetItemTransmogInfo(slot) end
    return list
end
