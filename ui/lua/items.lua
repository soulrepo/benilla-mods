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

-- Item::Location::FindLocationByGUID: where the player holds the item with that GUID string now:
-- worn (bags and bank bag slots included), in the bags, on the keyring, or in an open bank.
local function bank_open() return GetContainerNumSlots(-1) and GetContainerNumSlots(-1) > 0 end
local function find_guid(guid)
    for s = 1, 23 do
        if __classicapi_equip_guid(s) == guid then return "equip", s end
    end
    local bags = { 0, 1, 2, 3, 4, -2 }
    if bank_open() then
        for s = 64, 69 do
            if __classicapi_equip_guid(s) == guid then return "equip", s end
        end
        for _, b in ipairs({ -1, 5, 6, 7, 8, 9, 10 }) do table.insert(bags, b) end
    end
    for _, b in ipairs(bags) do
        for s = 1, GetContainerNumSlots(b) or 0 do
            if __classicapi_bag_guid(b, s) == guid then return "bag", b, s end
        end
    end
end
local function norm_guid(s)
    if not __classicapi_guid_ok(s) then return nil end
    local hex = string.upper(string.sub(s, 3))
    if string.len(hex) == 8 then hex = "00000000" .. hex end
    return "0x" .. hex
end

-- Item::Location::IsLocationArg: a table naming an equipment slot or a bag slot, or an item GUID.
local function location_parts(loc)
    if type(loc) == "string" then
        local g = norm_guid(loc)
        if g then return find_guid(g) end
        return nil
    end
    if type(loc) ~= "table" then return nil end
    if loc.GetEquipmentSlot and loc:GetEquipmentSlot() then return "equip", loc:GetEquipmentSlot() end
    if loc.GetBagAndSlot then
        local b, s = loc:GetBagAndSlot()
        if b and s then return "bag", b, s end
    end
    if loc.equipmentSlotIndex then return "equip", loc.equipmentSlotIndex end
    if loc.bagID and loc.slotIndex then return "bag", loc.bagID, loc.slotIndex end
end
local function is_location(loc)
    return type(loc) == "string" or location_parts(loc) ~= nil
end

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
-- IsItemDataCachedByID / RequestLoadItemDataByID (item/Data.cpp): the template cache itself; a
-- request asks the server for a template not yet cached, which 1.12's GetItemInfo never does.
function I.IsItemDataCachedByID(item)
    local id = item_id(item)
    if not id then error("Usage: local isCached = C_Item.IsItemDataCachedByID(itemInfo)", 2) end
    return record(id) ~= nil
end
function I.RequestLoadItemDataByID(item)
    local id = item_id(item)
    if not id then error("Usage: C_Item.RequestLoadItemDataByID(itemInfo)", 2) end
    -- One ITEM_DATA_LOAD_RESULT per call: at once for an item the client holds or an id that
    -- cannot be one, else when the server answers.
    if id <= 0 then return __classicapi_fire("ITEM_DATA_LOAD_RESULT", id, false) end
    if __classicapi_load("item", id, true) then __classicapi_fire("ITEM_DATA_LOAD_RESULT", id, true) end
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

-- GetItemFamily(itemInfo): the bag family bitmask (item/Info.cpp).
function I.GetItemFamily(item)
    local r = record(item_id(item), true)
    if r then return r.bagFamily end
end

-- ── C_Container (container/*.cpp) ─────────────────────────────────────────────────────────────
local C = C_Container

-- The bank is a container only at a banker (Item::Location::BankerOpen).
local banker_open = false
do
    local f = CreateFrame("Frame")
    f:RegisterEvent("BANKFRAME_OPENED")
    f:RegisterEvent("BANKFRAME_CLOSED")
    f:SetScript("OnEvent", function() banker_open = event == "BANKFRAME_OPENED" end)
end

-- Container::Bag::ViewFor: (slots, family) for a container that is there, nil for one that is not
-- (the keyring, an empty bag slot, the bank away from a banker).
local function bag_view(bag)
    if bag == 0 then return GetContainerNumSlots(0), 0 end
    if bag == -1 then
        if not banker_open then return nil end
        return GetContainerNumSlots(-1), 0
    end
    if bag < 1 or bag > 10 then return nil end
    local slots = GetContainerNumSlots(bag)
    if not slots or slots <= 0 then return nil end
    local link = GetInventoryItemLink("player", ContainerIDToInventoryID(bag))
    local r = record(link and item_id(link))
    return slots, r and r.bagFamily or 0
end

local function number_args(usage, n, ...)
    for i = 1, n do
        if type(arg[i]) ~= "number" and not tonumber(arg[i]) then error(usage, 3) end
    end
end

-- GetContainerNumFreeSlots(bagID) -> numFreeSlots, bagFamily; only 0 for a container not there.
function C.GetContainerNumFreeSlots(bag)
    number_args("Usage: C_Container.GetContainerNumFreeSlots(bagID)", 1, bag)
    bag = math.floor(tonumber(bag))
    local slots, family = bag_view(bag)
    if not slots then return 0 end
    local free = 0
    for s = 1, slots do
        if not GetContainerItemLink(bag, s) then free = free + 1 end
    end
    return free, family
end

-- GetContainerFreeSlots(bagID) -> { slot, ... }; nothing for a container not there.
function C.GetContainerFreeSlots(bag)
    number_args("Usage: C_Container.GetContainerFreeSlots(bagID)", 1, bag)
    bag = math.floor(tonumber(bag))
    local slots = bag_view(bag)
    if not slots then return end
    local t = {}
    for s = 1, slots do
        if not GetContainerItemLink(bag, s) then table.insert(t, s) end
    end
    return t
end

-- CalculateTotalNumberOfFreeBagSlots(): the free slots of the general-purpose bags 0-4.
function C.CalculateTotalNumberOfFreeBagSlots()
    local total = 0
    for bag = 0, 4 do
        local free, family = C.GetContainerNumFreeSlots(bag)
        if family == 0 then total = total + free end
    end
    return total
end

-- HasContainerItem(bagIndex, slotIndex).
function C.HasContainerItem(bag, slot)
    number_args("Usage: C_Container.HasContainerItem(bagIndex, slotIndex)", 2, bag, slot)
    return GetContainerItemLink(math.floor(tonumber(bag)), math.floor(tonumber(slot))) ~= nil
end

-- GetContainerItemQuestInfo(bag, slot) -> { isQuestItem, questID?, isActive }.
local function on_quest(quest)
    if not quest then return false end
    for i = 1, GetNumQuestLogEntries() do
        local _, _, _, header = GetQuestLogTitle(i)
        if not header then
            local id = GetQuestIDForLogIndex and GetQuestIDForLogIndex(i)
                or (C_QuestLog.GetQuestIDForLogIndex and C_QuestLog.GetQuestIDForLogIndex(i))
            if id == quest then return true end
        end
    end
    return false
end
function C.GetContainerItemQuestInfo(bag, slot)
    number_args("Usage: C_Container.GetContainerItemQuestInfo(containerIndex, slotIndex)", 2, bag, slot)
    local link = GetContainerItemLink(math.floor(tonumber(bag)), math.floor(tonumber(slot)))
    local r = link and record(item_id(link), true)
    local info = { isQuestItem = r ~= nil and r.classID == 12, isActive = false }
    if r and r.startQuest > 0 then
        info.questID = r.startQuest
        info.isActive = on_quest(r.startQuest)
    end
    return info
end

-- PlayerHasHearthstone() -> itemID: the Hearthstone, or any item whose use spell is its spell.
local function find_hearthstone()
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) do
            local id = item_id(GetContainerItemLink(bag, slot))
            if id and id > 0 then
                local r = id ~= 6948 and record(id)
                if id == 6948 or (r and r.useSpell == 8690) then return id, bag, slot end
            end
        end
    end
end
function C.PlayerHasHearthstone()
    return (find_hearthstone())
end
-- UseHearthstone() -> true when one was found and used.
function C.UseHearthstone()
    local id, bag, slot = find_hearthstone()
    if not id then return false end
    UseContainerItem(bag, slot)
    return true
end

-- SetBagPortraitTexture(texture, bagID): 1.12's own SetBagPortaitTexture, under the later
-- spelling too (container/Portrait.cpp registers the engine function under both).
SetBagPortraitTexture = SetBagPortraitTexture or SetBagPortaitTexture
C.SetBagPortraitTexture = SetBagPortraitTexture

-- C_Container.SetItemSearch / IsContainerFiltered and GetContainerItemInfo's isFiltered
-- (container/Search.cpp): one folded search text for every container. An item matches when the
-- text is in the name of an equipment set holding it, its name, its subclass's short name (not for
-- cloaks or the subclasses flagged no-search-name), or its equip slot's name; an uncached item
-- matches.
local search = ""
local function contains(text)
    if type(text) ~= "string" or text == "" then return false end
    return string.find(__classicapi_search_fold(text, GetLocale()), search, 1, true) ~= nil
end
local function in_matching_set(bag, slot)
    local E = C_EquipmentSet
    if not (E and E.GetEquipmentSetIDs and E.GetItemLocations) then return false end
    for _, id in ipairs(E.GetEquipmentSetIDs()) do
        local name = E.GetEquipmentSetInfo(id)
        for _, loc in pairs(E.GetItemLocations(id) or {}) do
            if type(loc) == "table" and loc.bagID == bag and loc.slotIndex == slot and contains(name) then
                return true
            end
        end
    end
    return false
end
local function item_filtered(bag, slot)
    if search == "" then return false end
    local link = GetContainerItemLink(bag, slot)
    if not link then return false end
    if in_matching_set(bag, slot) then return false end
    local r = record(item_id(link))
    if not r then return false end
    local _, _, name = string.find(link, "%[(.-)%]")
    if contains(name) then return false end
    if r.inventoryType ~= 16 and r.subClassSearchable and contains(r.subClassName) then return false end
    local key = INVTYPE[r.inventoryType]
    return not contains(key and getglobal(key))
end

function C.SetItemSearch(text)
    if type(text) ~= "string" and type(text) ~= "number" then
        error("Usage: C_Container.SetItemSearch(searchString)", 2)
    end
    local folded = __classicapi_search_fold(tostring(text), GetLocale())
    if folded == search then return end
    search = folded
    __classicapi_fire("INVENTORY_SEARCH_UPDATE")
end

-- True when a search is active and no item in the container matches it: an empty bag, an unknown
-- index and the bank away from a banker all read as filtered.
function C.IsContainerFiltered(bag)
    number_args("Usage: C_Container.IsContainerFiltered(containerIndex)", 1, bag)
    if search == "" then return false end
    bag = math.floor(tonumber(bag))
    local slots = 0
    if bag == -1 then slots = banker_open and GetContainerNumSlots(-1) or 0
    elseif bag == -2 or (bag >= 0 and bag <= 10) then slots = GetContainerNumSlots(bag) or 0 end
    for s = 1, slots do
        if GetContainerItemLink(bag, s) and not item_filtered(bag, s) then return false end
    end
    return true
end

-- GetContainerItemInfo's isFiltered (apis.lua) reads the same search.
__classicapi_item_filtered = item_filtered

-- The bag slot flags (container/SlotFlags.cpp): one word of Enum.BagSlotFlags bits per bag slot
-- (bags 1-4) and bank bag slot (5-10), in the bagSlotFlags1-4 / bankBagSlotFlags1-6 character
-- cvars (app/charcvars.rs keeps them in the character's config-cache, as upstream's
-- cvar/Character.cpp does).
local ALL_FLAGS = 0x3FF
local function flag_cvar(bag)
    if bag >= 1 and bag <= 4 then return "bagSlotFlags" .. bag end
    if bag >= 5 and bag <= 10 then return "bankBagSlotFlags" .. (bag - 4) end
end
for i = 1, 4 do __classicapi_register_cvar("bagSlotFlags" .. i, "0") end
for i = 1, 6 do __classicapi_register_cvar("bankBagSlotFlags" .. i, "0") end
local function read_flags(cvar)
    return math.mod(math.floor(tonumber(GetCVar(cvar)) or 0), ALL_FLAGS + 1)
end
local function band(a, b)
    local r, bit = 0, 1
    while a > 0 and b > 0 do
        if math.mod(a, 2) == 1 and math.mod(b, 2) == 1 then r = r + bit end
        a, b, bit = math.floor(a / 2), math.floor(b / 2), bit * 2
    end
    return r
end

-- bagIndex: a number in the int32 range; nil is the bare usage error.
local function bag_arg(v, usage)
    if v == nil then error(usage, 3) end
    local n = tonumber(v)
    if not n or n ~= n or n < -2147483648 or n > 2147483647 then
        error("outside of expected range -2147483648 to 2147483647 - " .. usage, 3)
    end
    return n >= 0 and math.floor(n) or math.ceil(n)
end
-- flag: a BagSlotFlags value, any bits of them.
local function flag_arg(v, usage)
    local n = tonumber(v)
    if not n or not (n > -1 and n < ALL_FLAGS + 1) then error(usage, 3) end
    return math.floor(n)
end

function C.GetBagSlotFlag(bag, flag)
    local usage = "Usage: local isSet = C_Container.GetBagSlotFlag(bagIndex, flag)"
    bag, flag = bag_arg(bag, usage), flag_arg(flag, usage)
    local cvar = flag_cvar(bag)
    return cvar ~= nil and band(read_flags(cvar), flag) ~= 0
end

function C.SetBagSlotFlag(bag, flag, isSet)
    local usage = "Usage: C_Container.SetBagSlotFlag(bagIndex, flag, isSet)"
    bag, flag = bag_arg(bag, usage), flag_arg(flag, usage)
    if isSet == nil then error(usage, 2) end
    local cvar = flag_cvar(bag)
    if not cvar then return end
    local before = read_flags(cvar)
    local after = isSet and (before + flag - band(before, flag)) or (before - band(before, flag))
    if after == before then return end
    SetCVar(cvar, tostring(after))
    __classicapi_fire(bag <= 4 and "BAG_SLOT_FLAGS_UPDATED" or "BANK_BAG_SLOT_FLAGS_UPDATED", bag)
end

-- IsBagSlotFlagEnabledOnOtherBankBags(bagIndex, flagIndex): a bank bag slot other than position
-- bagIndex - 1 has bit flagIndex (from 1). Upstream copies the later client's skip as it is.
function C.IsBagSlotFlagEnabledOnOtherBankBags(bag, index)
    local usage = "Usage: local isSet = C_Container.IsBagSlotFlagEnabledOnOtherBankBags(bagIndex, flagIndex)"
    bag = bag_arg(bag, usage)
    if index == nil then error(usage, 2) end
    local n = tonumber(index)
    if not n or n ~= n or n < 0 or n > 4294967295 then
        error("outside of expected range 0 to 4294967295 - " .. usage, 2)
    end
    local mask = 2 ^ math.mod(math.floor(n) - 1 + 32, 32)
    for i = 0, 5 do
        if i ~= bag - 1 and band(read_flags("bankBagSlotFlags" .. (i + 1)), mask) == mask then return true end
    end
    return false
end

LE_BAG_FILTER_FLAG_IGNORE_CLEANUP = LE_BAG_FILTER_FLAG_IGNORE_CLEANUP or 1
LE_BAG_FILTER_FLAG_EQUIPMENT = LE_BAG_FILTER_FLAG_EQUIPMENT or 2
LE_BAG_FILTER_FLAG_CONSUMABLES = LE_BAG_FILTER_FLAG_CONSUMABLES or 3
LE_BAG_FILTER_FLAG_TRADE_GOODS = LE_BAG_FILTER_FLAG_TRADE_GOODS or 4
LE_BAG_FILTER_FLAG_JUNK = LE_BAG_FILTER_FLAG_JUNK or 5
NUM_LE_BAG_FILTER_FLAGS = NUM_LE_BAG_FILTER_FLAGS or 5

-- SwapItems(srcBag, srcSlot, dstBag, dstSlot) -> sent (container/SwapItems.cpp): the whole stack
-- between two bag slots; false for an empty source or a slot that is not there. A held item goes
-- back first, as upstream clears the cursor before its send.
local function slot_there(bag, slot)
    local n = bag == -1 and (banker_open and GetContainerNumSlots(-1) or 0) or GetContainerNumSlots(bag)
    return n and slot >= 1 and slot <= n
end
function C.SwapItems(sb, ss, db, ds)
    number_args("Usage: C_Container.SwapItems(srcBag, srcSlot, dstBag, dstSlot)", 4, sb, ss, db, ds)
    sb, ss, db, ds = math.floor(sb), math.floor(ss), math.floor(db), math.floor(ds)
    if not GetContainerItemLink(sb, ss) or not slot_there(sb, ss) or not slot_there(db, ds) then return false end
    if CursorHasItem() then ClearCursor() end
    __classicapi_swap(sb, ss, db, ds)
    return true
end

-- AutoStoreItem(srcBag, srcSlot[, dstBag]) -> sent (container/AutoStoreItem.cpp): into a bag 0-4
-- with the server picking the slot, or across the bank (a bank source into the bags with dstBag 0,
-- a bag source into the bank with dstBag -1). Single bank bags are not addressable.
local function is_bank(bag) return bag == -1 or (bag >= 5 and bag <= 10) end
function C.AutoStoreItem(sb, ss, db)
    number_args("Usage: C_Container.AutoStoreItem(srcBag, srcSlot [, dstBag])", 2, sb, ss)
    sb, ss = math.floor(sb), math.floor(ss)
    db = tonumber(db) and math.floor(db) or 0
    if not GetContainerItemLink(sb, ss) or not slot_there(sb, ss) then return false end
    local cross
    if is_bank(sb) then
        if db ~= 0 then return false end
        cross = true
    elseif db == -1 then
        cross = true
    elseif db < 0 or db > 4 or (db > 0 and not bag_view(db)) then
        return false
    end
    __classicapi_autostore(sb, ss, db, cross and true or false)
    return true
end

-- GetContainerItemDurability(bag, slot) -> current, maximum (container/Durability.cpp).
function C.GetContainerItemDurability(bag, slot)
    number_args("Usage: C_Container.GetContainerItemDurability(containerIndex, slotIndex)", 2, bag, slot)
    slot = math.floor(slot)
    if slot < 1 then return end
    return __classicapi_bag_durability(math.floor(bag), slot)
end

-- GetContainerItemRepairCost(bag, slot) -> copper (container/RepairCost.cpp): 0 for an empty slot
-- or nothing to repair; the merchant discount only while a merchant window is open.
function C.GetContainerItemRepairCost(bag, slot)
    number_args("Usage: C_Container.GetContainerItemRepairCost(containerIndex, slotIndex)", 2, bag, slot)
    slot = math.floor(slot)
    if slot < 1 then return 0 end
    return __classicapi_bag_repair_cost(math.floor(bag), slot)
end

-- The item object's GUID string at a location (Item::Location::Resolve -> Object::Guid).
local function location_guid(loc)
    if type(loc) == "string" then return norm_guid(loc) and find_guid(norm_guid(loc)) and norm_guid(loc) end
    local kind, a, b = location_parts(loc)
    if kind == "equip" then return __classicapi_equip_guid(math.floor(a)) end
    if kind == "bag" then return __classicapi_bag_guid(math.floor(a), math.floor(b)) end
end

-- GetItemGUID(itemLocation) -> "0xHHHHHHHHLLLLLLLL" (item/GUID.cpp); nil for an empty slot.
function I.GetItemGUID(loc)
    if not is_location(loc) then error("Usage: C_Item.GetItemGUID(itemLocation)", 2) end
    return location_guid(loc)
end

-- GetStackCount(itemLocation or GUID) (item/StackCount.cpp): the stack's size, 0 for an empty slot
-- or an argument that names no item. A GUID finds a sold item in the buyback too.
function I.GetStackCount(loc)
    local guid = location_guid(loc)
    if not guid and type(loc) == "string" then guid = norm_guid(loc) end
    return guid and __classicapi_stack_count(guid, type(loc) == "string" and not find_guid(guid)) or 0
end

-- IsItemGUIDInInventory(itemGUID): worn (slots 1-19) or in bags 0-4; never the bank.
function I.IsItemGUIDInInventory(guid)
    if type(guid) ~= "string" and type(guid) ~= "number" then
        error('Usage: C_Item.IsItemGUIDInInventory("itemGUID")', 2)
    end
    local g = norm_guid(tostring(guid))
    if not g then return false end
    for s = 1, 19 do
        if __classicapi_equip_guid(s) == g then return true end
    end
    for b = 0, 4 do
        for s = 1, GetContainerNumSlots(b) or 0 do
            if __classicapi_bag_guid(b, s) == g then return true end
        end
    end
    return false
end

-- GetItemLocation(itemGUID) -> ItemLocation (item/GetItemLocation.cpp); nil when not held there.
function I.GetItemLocation(guid)
    if type(guid) ~= "string" then error("Usage: C_Item.GetItemLocation(itemGUID)", 2) end
    local g = norm_guid(guid)
    if not g then return nil end
    local kind, a, b = find_guid(g)
    if kind == "equip" then return ItemLocation:CreateFromEquipmentSlot(a) end
    if kind == "bag" then return ItemLocation:CreateFromBagAndSlot(a, b) end
end

-- IsLocked / LockItem / UnlockItem / LockItemByGUID / UnlockAllItems (item/Lock.cpp): the
-- client's own item lock, a UI hint the server knows nothing of.
function I.IsLocked(loc)
    if not is_location(loc) then return false end
    local g = location_guid(loc)
    return g ~= nil and __classicapi_is_locked(g)
end
function I.LockItem(loc)
    if not is_location(loc) then error("Usage: C_Item.LockItem(itemLocation)", 2) end
    local g = location_guid(loc)
    if g then __classicapi_set_lock(g, true) end
end
function I.UnlockItem(loc)
    if not is_location(loc) then error("Usage: C_Item.UnlockItem(itemLocation)", 2) end
    local g = location_guid(loc)
    if g then __classicapi_set_lock(g, false) end
end
function I.LockItemByGUID(guid)
    if type(guid) ~= "string" and type(guid) ~= "number" then
        error("Usage: C_Item.LockItemByGUID(itemGUID)", 2)
    end
    local g = norm_guid(tostring(guid))
    if g then __classicapi_set_lock(g, true) end
end
function I.UnlockAllItems() __classicapi_unlock_all() end

-- C_Item.GetItemClassInfo / GetItemSubClassInfo (item/TypeInfo.cpp), the globals' twins.
I.GetItemClassInfo = __classicapi_item_class_info
I.GetItemSubClassInfo = __classicapi_item_subclass_info

-- Enum.InventoryType, Enum.ItemClass, Enum.ItemQuality (item/TypeInfo.cpp).
Enum = Enum or {}
Enum.InventoryType = Enum.InventoryType or {
    IndexNonEquipType = 0, IndexHeadType = 1, IndexNeckType = 2, IndexShoulderType = 3,
    IndexBodyType = 4, IndexChestType = 5, IndexWaistType = 6, IndexLegsType = 7,
    IndexFeetType = 8, IndexWristType = 9, IndexHandType = 10, IndexFingerType = 11,
    IndexTrinketType = 12, IndexWeaponType = 13, IndexShieldType = 14, IndexRangedType = 15,
    IndexCloakType = 16, Index2HweaponType = 17, IndexBagType = 18, IndexTabardType = 19,
    IndexRobeType = 20, IndexWeaponmainhandType = 21, IndexWeaponoffhandType = 22,
    IndexHoldableType = 23, IndexAmmoType = 24, IndexThrownType = 25, IndexRangedrightType = 26,
    IndexQuiverType = 27, IndexRelicType = 28, IndexProfessionToolType = 29,
    IndexProfessionGearType = 30, IndexEquipablespellOffensiveType = 31,
    IndexEquipablespellUtilityType = 32, IndexEquipablespellDefensiveType = 33,
    IndexEquipablespellWeaponType = 34,
}
Enum.ItemClass = Enum.ItemClass or {
    Consumable = 0, Container = 1, Weapon = 2, Gem = 3, Armor = 4, Reagent = 5, Projectile = 6,
    Tradegoods = 7, ItemEnhancement = 8, Recipe = 9, CurrencyTokenObsolete = 10, Quiver = 11,
    Questitem = 12, Key = 13, PermanentObsolete = 14, Miscellaneous = 15, Glyph = 16,
    Battlepet = 17, WoWToken = 18, Profession = 19,
}
Enum.ItemQuality = Enum.ItemQuality or {
    Poor = 0, Common = 1, Uncommon = 2, Rare = 3, Epic = 4, Legendary = 5, Artifact = 6,
}

-- C_Item.GetItemStats(item[, statTable]) / GetItemStatDelta(item1, item2[, statTable])
-- (item/Stats.cpp): a link (its random suffix counts), an item string or an item ID. A passed
-- table is filled and returned, not cleared first. Nothing when an item is not cached.
local function item_and_suffix(item)
    if type(item) == "number" then return math.floor(item), 0 end
    if type(item) ~= "string" then return nil end
    local _, _, id, rest = string.find(item, "item:(%-?%d+)(.*)")
    if id then
        local _, _, sfx = string.find(rest, "^:%-?%d*:(%-?%d+)")
        return tonumber(id), tonumber(sfx) or 0
    end
    local n = tonumber(item)
    if n then return math.floor(n), 0 end
    local link = select(2, GetItemInfo(item))
    if link then return item_and_suffix(link) end
end
local function fill(dst, src)
    if type(dst) ~= "table" then return src end
    for k, v in pairs(src) do dst[k] = v end
    return dst
end
function I.GetItemStats(item, t)
    local id, sfx = item_and_suffix(item)
    if not id or id <= 0 or (t ~= nil and type(t) ~= "table") then
        error("Usage: C_Item.GetItemStats(itemLink[, statTable])", 2)
    end
    local stats = __classicapi_item_stats(id, sfx)
    if stats then return fill(t, stats) end
end
function I.GetItemStatDelta(item1, item2, t)
    local id1, sfx1 = item_and_suffix(item1)
    local id2, sfx2 = item_and_suffix(item2)
    if not id1 or id1 <= 0 or not id2 or id2 <= 0 or (t ~= nil and type(t) ~= "table") then
        error("Usage: C_Item.GetItemStatDelta(itemLink1, itemLink2[, statTable])", 2)
    end
    local stats = __classicapi_item_stats(id1, sfx1, id2, sfx2)
    if stats then return fill(t, stats) end
end

-- The spell waiting for an item (spell/TargetItem.cpp): SpellCanTargetItem, SpellTargetItem,
-- C_Spell.TargetSpellIsEnchanting / GetTargetSpellID, C_Item.DoesItemMatchTargetEnchantingSpell,
-- and UPDATE_SPELL_TARGET_ITEM_CONTEXT / ENCHANT_SPELL_SELECTED when that spell changes.
local function target_spell()
    local wants, spell = __classicapi_item_target()
    return wants, spell or 0
end
local function enchanting()
    local wants, spell = target_spell()
    if not wants then return nil end
    local cls, sub, inv = __classicapi_enchant_spell(spell)
    if cls then return cls, sub, inv end
end
local function bit_set(mask, n) return math.mod(math.floor(mask / 2 ^ n), 2) == 1 end
function SpellCanTargetItem() return (target_spell()) and true or false end
function C_Spell.GetTargetSpellID()
    local wants, spell = target_spell()
    return spell
end
function C_Spell.TargetSpellIsEnchanting() return enchanting() ~= nil end
function I.DoesItemMatchTargetEnchantingSpell(loc)
    if not is_location(loc) then
        error("Usage: C_Item.DoesItemMatchTargetEnchantingSpell(itemLocation)", 2)
    end
    local cls, sub, inv = enchanting()
    if not cls then return false end
    local id = location_item_id(loc)
    if id <= 0 then return false end
    -- A missing record answers 0 for every field, as the engine's lookups do.
    local r = record(id) or { flags = 0, classID = 0, subClassID = 0, inventoryType = 0 }
    if bit_set(r.flags, 13) then return false end -- ITEM_FLAG_CHARTER
    if sub ~= 0 then
        if r.classID ~= cls or not bit_set(sub, math.mod(r.subClassID, 32)) then return false end
    end
    if inv ~= 0 and not bit_set(inv, math.mod(r.inventoryType, 32)) then return false end
    return true
end
function SpellTargetItem(item)
    if not target_spell() then return end
    if type(item) ~= "number" and type(item) ~= "string" then
        error('Usage: SpellTargetItem(itemID|"name"|"itemlink")', 2)
    end
    local id = item_id(item)
    local name = not (id and id > 0) and item or nil
    local function matches(link)
        if not link then return false end
        if id and id > 0 then return item_id(link) == id end
        local _, _, n = string.find(link, "%[(.-)%]")
        return n and string.lower(n) == string.lower(name)
    end
    for s = 1, 19 do
        if matches(GetInventoryItemLink("player", s)) then return __classicapi_pick_item(-100, s) end
    end
    for b = 0, 4 do
        for s = 1, GetContainerNumSlots(b) or 0 do
            if matches(GetContainerItemLink(b, s)) then return __classicapi_pick_item(b, s) end
        end
    end
end
do
    local seen = 0
    local f = CreateFrame("Frame")
    f:SetScript("OnUpdate", function()
        local wants, spell = target_spell()
        if not wants then spell = 0 elseif spell == 0 then return end
        if spell == seen then return end
        seen = spell
        __classicapi_fire("UPDATE_SPELL_TARGET_ITEM_CONTEXT")
        if enchanting() then __classicapi_fire("ENCHANT_SPELL_SELECTED") end
    end)
end

-- C_QuestLog.GetQuestDialogInfo() -> table | nil (quest/Dialog.cpp): the open questgiver panel,
-- with only the fields its panel carries.
local PANEL_TEXT = { [0] = "GetGreetingText", "GetQuestText", "GetProgressText", "GetRewardText" }
function C_QuestLog.GetQuestDialogInfo()
    local d = __classicapi_quest_dialog()
    if not d then return nil end
    local t = { questGiverGUID = d.giver, panelType = d.panel, text = getglobal(PANEL_TEXT[d.panel])() }
    if d.panel == 0 then return t end
    t.questID = d.quest
    t.title = GetTitleText()
    t.requiredMoney = GetQuestMoneyToGet()
    if d.panel == 1 then t.objectives = GetObjectiveText() end
    if d.panel == 1 or d.panel == 3 then
        t.rewardMoney = GetRewardMoney()
        t.rewardSpellID = d.rewardSpell
        t.rewardItems = d.rewards
        t.choiceItems = d.choices
    else
        t.requiredItems = d.required
        t.isCompletable = IsQuestCompletable() and true or false
    end
    return t
end

-- C_Sound.PlayItemSound(soundType, item) (sound/ItemSound.cpp): the sound of a carried item, named
-- by location, GUID, ID, link or name; any other is silent.
C_Sound = C_Sound or {}
function C_Sound.PlayItemSound(soundType, item)
    soundType = tonumber(soundType)
    if not soundType then error("Usage: C_Sound.PlayItemSound(soundType, item)", 2) end
    soundType = soundType < 0 and math.ceil(soundType) or math.floor(soundType)
    if soundType < 0 or soundType > 3 or item == nil then return end
    local id
    if type(item) == "table" then
        id = location_item_id(item)
    else
        id = named_item_id(item)
        if not id and is_location(item) then id = location_item_id(item) end
        if id and id > 0 and (C_Item.GetItemCount(id) or 0) == 0 then id = nil end
    end
    if id and id > 0 then __classicapi_item_sound(soundType, id) end
end
