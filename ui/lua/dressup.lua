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
for name, values in pairs({
    EncodingLimits = { EncodingDecompressSizeLimit = 104857600, EncodingStackSizeLimit = 100 },
    LossOfControlConsts = { LOSS_OF_CONTROL_ACTIVE_INDEX = 1 },
    MoneyFormattingConstants = { GOLD_REWARD_THRESHOLD_TO_HIDE_COPPER = 10 },
    RaidMarkerConsts = { MAX_RAID_TARGETS_USER = 8, MAX_RAID_TARGETS_RESTRICTED = 8,
        MAX_VALID_RAID_TARGETS = 0, MAX_RAID_MARKERS = 8 },
}) do
    Constants[name] = Constants[name] or {}
    for k, v in pairs(values) do Constants[name][k] = v end
end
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

local bareUnits = setmetatable({}, { __mode = "k" })   -- SetAutoDress(false)

local function rebuilt(self, dressing)
    local was = worn[self] or {}
    if bareUnits[self] and not dressing then
        -- Its unit's equipment stays off, with no OnDressModel.
        stock.Undress(self)
        worn[self] = {}
        return
    end
    local now = from_player()
    worn[self] = now
    steps(self, was, now)
end

m.Dress = function(self, ...)
    local r = stock.Dress(self, unpack(arg))
    rebuilt(self, true)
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
-- What a try-on of this item comes to (TryOnResult).
local ARMOR = { [1] = 1, [3] = 1, [4] = 1, [5] = 1, [6] = 1, [7] = 1, [8] = 1, [9] = 1, [10] = 1,
    [16] = 1, [19] = 1, [20] = 1 }
local HELD = { [13] = 1, [14] = 1, [15] = 1, [17] = 1, [21] = 1, [22] = 1, [23] = 1, [25] = 1, [26] = 1 }
local function result(self, id)
    local R = Enum.ItemTryOnReason
    local record = id and __classicapi_item_record(id)
    if not record then return R.DataPending end
    local _, _, stands = __classicapi_pane(self)
    if not stands then return R.NotEquippable end
    if ARMOR[record.inventoryType] or HELD[record.inventoryType] then return R.Success end
    return R.NotEquippable
end

m.TryOn = function(self, item, ...)
    stock.TryOn(self, item, unpack(arg))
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
    if not id then return Enum.ItemTryOnReason.NotEquippable end
    return result(self, id)
end

-- SetItemTransmogInfo(info[, slot, ignoreChildItems]) -> Enum.ItemTryOnReason: a try-on that
-- shows no error. The hand the slot names is the core's own choice here, and an illusion is not
-- drawn.
m.SetItemTransmogInfo = function(self, info)
    if type(info) ~= "table" then
        error("Usage: local result = self:SetItemTransmogInfo(itemTransmogInfo [, inventorySlot, ignoreChildItems])", 2)
    end
    local id = tonumber(info.appearanceID) or 0
    if id <= 0 then return Enum.ItemTryOnReason.NotEquippable end
    local record = __classicapi_item_record(id, true)
    if record and not (ARMOR[record.inventoryType] or HELD[record.inventoryType]) then
        return Enum.ItemTryOnReason.NotEquippable
    end
    return self:TryOn(id)
end

-- IsSlotAllowed(slot), IsSlotVisible(slot): with a model, a slot the model shows something in.
local SHOWN = { [1] = 1, [3] = 1, [4] = 1, [5] = 1, [6] = 1, [7] = 1, [8] = 1, [9] = 1, [10] = 1,
    [15] = 1, [16] = 1, [17] = 1, [19] = 1 }
for _, name in ipairs({ "IsSlotAllowed", "IsSlotVisible" }) do
    local n = name
    m[n] = function(self, slot)
        slot = tonumber(slot)
        if not slot then error("Usage: " .. (self:GetName() or "<unnamed>") .. ":" .. n .. "(slot)", 2) end
        local _, _, stands = __classicapi_pane(self)
        return stands and SHOWN[math.floor(slot)] ~= nil
    end
end

function m.IsGeoReady(self)
    local _, _, stands = __classicapi_pane(self)
    return stands
end

function m.SetAutoDress(self, on)
    bareUnits[self] = (on == nil or on == false) or nil
end
function m.GetAutoDress(self) return not bareUnits[self] end

-- SetSheathed(sheathed[, hideWeapons]): the weapons in the hands, at their sheaths, or away. The
-- core's dressing room is one room, so its panes share the weapons' place.
local sheathed = setmetatable({}, { __mode = "k" })
function m.SetSheathed(self, on, hide)
    on, hide = on ~= nil and on ~= false, hide ~= nil and hide ~= false
    local was = sheathed[self] or { false, false }
    sheathed[self] = { on, hide }
    __classicapi_pane_weapons(on, hide)
    local _, _, stands = __classicapi_pane(self)
    if stands and (was[1] ~= on or was[2] ~= hide) then
        local t = worn[self] or from_player()
        for _ = 1, 2 + (t[16] and 1 or 0) + (t[17] and 1 or 0) do dressed(self) end
    end
end
function m.GetSheathed(self) return sheathed[self] ~= nil and sheathed[self][1] end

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
