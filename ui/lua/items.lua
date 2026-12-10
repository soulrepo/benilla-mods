-- ClassicAPI's C_Item readers off the item template (item/MaxStackSize.cpp, SellPrice.cpp,
-- Spell.cpp, Consumable.cpp, Equipment.cpp, Info.cpp, Set.cpp, Uniqueness.cpp, Data.cpp,
-- TypeInfo.cpp). An uncached item answers nothing; the ByID forms ask for it, as upstream warms
-- the cache.

local I = C_Item

-- Item::Arg::ResolveItemID: a number, a numeric string, or the id after "item:" in a link.
local function item_id(item)
    if type(item) == "number" then return math.floor(item) end
    if type(item) ~= "string" then return nil end
    local _, _, id = string.find(item, "item:(%-?%d+)")
    return tonumber(id) or tonumber(item)
end

-- Item::Location::IsLocationArg: a table naming an equipment slot or a bag slot.
local function location_parts(loc)
    if type(loc) ~= "table" then return nil end
    if loc.GetEquipmentSlot and loc:GetEquipmentSlot() then return "equip", loc:GetEquipmentSlot() end
    if loc.GetBagAndSlot then
        local b, s = loc:GetBagAndSlot()
        if b and s then return "bag", b, s end
    end
    if loc.equipmentSlotIndex then return "equip", loc.equipmentSlotIndex end
    if loc.bagID and loc.slotIndex then return "bag", loc.bagID, loc.slotIndex end
end
local function is_location(loc) return location_parts(loc) ~= nil end

-- The item ID at a location (Item::Location::Resolve -> Item::ID::FromCGItem), 0 for an empty slot.
local function location_item_id(loc)
    local kind, a, b = location_parts(loc)
    local link
    if kind == "equip" then link = GetInventoryItemLink("player", a)
    elseif kind == "bag" then link = GetContainerItemLink(a, b) end
    return link and item_id(link) or 0
end

local function located(usage)
    return function(loc)
        if not is_location(loc) then error(usage, 2) end
        return location_item_id(loc)
    end
end

local function record(id, warm)
    if not id or id <= 0 then return nil end
    return __classicapi_item_record(id, warm)
end

-- GetItemMaxStackSize / ByID: the type's stack cap.
local stack_loc = located("Usage: C_Item.GetItemMaxStackSize(itemLocation)")
function I.GetItemMaxStackSize(loc)
    local r = record(stack_loc(loc), true)
    if r then return r.stackable end
end
function I.GetItemMaxStackSizeByID(item)
    local r = record(item_id(item), true)
    if r then return r.stackable end
end

-- GetItemSellPrice / ByID: the vendor price per unit, in copper.
local sell_loc = located("Usage: C_Item.GetItemSellPrice(itemLocation)")
function I.GetItemSellPrice(loc)
    local r = record(sell_loc(loc), true)
    if r then return r.sellPrice end
end
function I.GetItemSellPriceByID(item)
    local r = record(item_id(item), true)
    if r then return r.sellPrice end
end

-- GetItemSpell(item) -> spellName, spellID: the "Use:" spell.
function I.GetItemSpell(item)
    local id = item_id(item)
    if not id or id <= 0 then return end
    local r = record(id, true)
    local spell = r and r.useSpell
    if not spell then return end
    local name = GetSpellInfo(spell)
    if not name then return end
    return name, spell
end
GetItemSpell = GetItemSpell or I.GetItemSpell

-- The item an ID, a link, or a carried or equipped item's name names (Item::Location::IDForArg).
local function named_item_id(item)
    local id = item_id(item)
    if id or type(item) ~= "string" then return id end
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) do
            local link = GetContainerItemLink(bag, slot)
            local _, _, lid, name = link and string.find(link, "item:(%d+).-%[(.-)%]")
            if name == item then return tonumber(lid) end
        end
    end
    for slot = 0, 19 do
        local link = GetInventoryItemLink("player", slot)
        local _, _, lid, name = link and string.find(link, "item:(%d+).-%[(.-)%]")
        if name == item then return tonumber(lid) end
    end
end

-- IsConsumableItem / IsEquippableItem: off the cached template, no load fired.
function I.IsConsumableItem(item)
    local r = record(named_item_id(item))
    return r ~= nil and r.consumable
end
function I.IsEquippableItem(item)
    local r = record(named_item_id(item))
    return r ~= nil and r.inventoryType ~= 0
end

-- GetItemIDForItemInfo(itemInfo): the ID of an ID, item string or link; nothing for a name.
function I.GetItemIDForItemInfo(item)
    local id = item_id(item)
    if id and id > 0 then return id end
end

-- GetItemIcon(itemLocation).
local icon_loc = located("Usage: C_Item.GetItemIcon(itemLocation)")
function I.GetItemIcon(loc)
    local r = record(icon_loc(loc))
    if r then return r.icon end
end

-- GetItemSetID(itemLocation) / GetItemSetIDByID(itemInfo): nil for an item in no set.
local set_loc = located("Usage: C_Item.GetItemSetID(itemLocation)")
function I.GetItemSetID(loc)
    local r = record(set_loc(loc), true)
    if r and r.itemSet ~= 0 then return r.itemSet end
end
function I.GetItemSetIDByID(item)
    local r = record(item_id(item), true)
    if r and r.itemSet ~= 0 then return r.itemSet end
end

-- GetItemUniqueness(itemLocation) -> limitCategory (none in this client), limitMax.
function I.GetItemUniqueness(loc)
    if not is_location(loc) then return end
    local r = record(location_item_id(loc), true)
    if r then return 0, r.maxCount end
end

-- IsItemDataCached(itemLocation) / RequestLoadItemData(itemLocation): a location that holds no
-- item raises, as the later readers do.
function I.IsItemDataCached(loc)
    local id = is_location(loc) and location_item_id(loc) or 0
    if id <= 0 then error("Usage: local isCached = C_Item.IsItemDataCached(itemLocation)", 2) end
    return record(id) ~= nil
end
function I.RequestLoadItemData(loc)
    local id = is_location(loc) and location_item_id(loc) or 0
    if id <= 0 then error("Usage: C_Item.RequestLoadItemData(itemLocation)", 2) end
    return I.RequestLoadItemDataByID(id)
end

-- GetItemInventorySlotKey / Info: the INVTYPE key of an inventory type, and its global string.
local INVTYPE = {
    [1] = "INVTYPE_HEAD", [2] = "INVTYPE_NECK", [3] = "INVTYPE_SHOULDER", [4] = "INVTYPE_BODY",
    [5] = "INVTYPE_CHEST", [6] = "INVTYPE_WAIST", [7] = "INVTYPE_LEGS", [8] = "INVTYPE_FEET",
    [9] = "INVTYPE_WRIST", [10] = "INVTYPE_HAND", [11] = "INVTYPE_FINGER", [12] = "INVTYPE_TRINKET",
    [13] = "INVTYPE_WEAPON", [14] = "INVTYPE_SHIELD", [15] = "INVTYPE_RANGED", [16] = "INVTYPE_CLOAK",
    [17] = "INVTYPE_2HWEAPON", [18] = "INVTYPE_BAG", [19] = "INVTYPE_TABARD", [20] = "INVTYPE_ROBE",
    [21] = "INVTYPE_WEAPONMAINHAND", [22] = "INVTYPE_WEAPONOFFHAND", [23] = "INVTYPE_HOLDABLE",
    [24] = "INVTYPE_AMMO", [25] = "INVTYPE_THROWN", [26] = "INVTYPE_RANGEDRIGHT", [27] = "INVTYPE_QUIVER",
    [28] = "INVTYPE_RELIC",
}
function I.GetItemInventorySlotKey(slot)
    if type(slot) ~= "number" and not tonumber(slot) then
        error("Usage: C_Item.GetItemInventorySlotKey(inventorySlot)", 2)
    end
    return INVTYPE[math.floor(tonumber(slot))]
end
function I.GetItemInventorySlotInfo(slot)
    if type(slot) ~= "number" and not tonumber(slot) then
        error("Usage: C_Item.GetItemInventorySlotInfo(inventorySlot)", 2)
    end
    local key = INVTYPE[math.floor(tonumber(slot))]
    if not key then return nil end
    local text = getglobal(key)
    return type(text) == "string" and text or key
end
