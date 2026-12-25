-- benilla-octo: C_EquipmentSet (docs/API.md "EquipmentSet"), which the DLL keeps in native code.
-- Sets are per character, kept in the SavedVariablesPerCharacter ClassicAPI_EquipmentSets
-- (the DLL writes WTF\...\ClassicAPI_EquipmentSets.txt). A set remembers each slot's item guid
-- and item id; UseEquipmentSet moves each item that is not in its slot, one pickup and drop
-- at a time, waiting out the server's locks between moves.

C_EquipmentSet = C_EquipmentSet or {}
local E = C_EquipmentSet

local SLOTS = 19
local WEAPON_SLOTS = { [16] = true, [17] = true, [18] = true }
local ignoredForSave = {}
local swapping = false

local function db()
    ClassicAPI_EquipmentSets = ClassicAPI_EquipmentSets or { nextID = 1, sets = {} }
    return ClassicAPI_EquipmentSets
end

local function find(setID)
    for i, s in ipairs(db().sets) do
        if s.id == setID then return s, i end
    end
end

local function item_id(link)
    if type(link) ~= "string" then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id)
end

local function bank_open() return BankFrame and BankFrame:IsShown() end

-- Every bag slot the player can reach now: bags 0-4, and the bank while it is open.
local function bag_list()
    local list = { 0, 1, 2, 3, 4 }
    if bank_open() then
        table.insert(list, -1)
        for b = 5, 10 do table.insert(list, b) end
    end
    return list
end

-- Where an item guid is now: "equipped", slot | "bag", bag, slot | nil.
local function locate(guid)
    if not guid then return nil end
    for slot = 1, SLOTS do
        if __classicapi_item_guid(nil, slot) == guid then return "equipped", slot end
    end
    for _, bag in ipairs(bag_list()) do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            if __classicapi_item_guid(bag, slot) == guid then return "bag", bag, slot end
        end
    end
    return nil
end

local function snapshot(set)
    set.slots = {}
    for slot = 1, SLOTS do
        if ignoredForSave[slot] then
            set.slots[slot] = { ignored = true }
        else
            local guid = __classicapi_item_guid(nil, slot)
            set.slots[slot] = { guid = guid, itemID = guid and item_id(GetInventoryItemLink("player", slot)) or nil }
        end
    end
end

local function valid_name(name)
    if type(name) ~= "string" or string.find(name, "[\r\n]") or string.len(name) >= 32 then
        error("Invalid string for setName", 3)
    end
    return (string.gsub(name, "|", ""))
end

-- The set's buttons (equipmentset/Action.cpp): signalled again, or cleared with the set.
local function buttons(setID, repaint)
    if __classicapi_set_slots then __classicapi_set_slots(setID, repaint) end
end

local function changed()
    if __classicapi_fire then __classicapi_fire("EQUIPMENT_SETS_CHANGED") end
end

function E.CanUseEquipmentSets() return not swapping end
function E.GetNumEquipmentSets() return table.getn(db().sets) end
function E.GetEquipmentSetIDs()
    local out = {}
    for _, s in ipairs(db().sets) do table.insert(out, s.id) end
    return out
end
function E.GetEquipmentSetID(name)
    for _, s in ipairs(db().sets) do
        if s.name == name then return s.id end
    end
end

function E.GetEquipmentSetInfo(setID)
    local s = find(setID)
    if not s then return end
    local numItems, numEquipped, numInInventory, numMissing, numIgnored = 0, 0, 0, 0, 0
    local isEquipped = true
    for slot = 1, SLOTS do
        local e = s.slots[slot] or {}
        if e.ignored then
            numIgnored = numIgnored + 1
        elseif e.guid then
            numItems = numItems + 1
            local where, a = locate(e.guid)
            if where == "equipped" then
                numEquipped = numEquipped + 1
                if a ~= slot then isEquipped = false end
            elseif where == "bag" then
                numInInventory = numInInventory + 1
                isEquipped = false
            else
                numMissing = numMissing + 1
                isEquipped = false
            end
        elseif __classicapi_item_guid(nil, slot) then
            isEquipped = false
        end
    end
    return s.name, s.icon, s.id, isEquipped, numItems, numEquipped, numInInventory, numMissing, numIgnored
end

function E.GetIgnoredSlots(setID)
    local out, s = {}, find(setID)
    if not s then return out end
    for slot = 1, SLOTS do
        if (s.slots[slot] or {}).ignored then table.insert(out, slot) end
    end
    return out
end

function E.GetItemIDs(setID)
    local out, s = {}, find(setID)
    if not s then return out end
    for slot = 1, SLOTS do
        local e = s.slots[slot] or {}
        out[slot] = e.ignored and 1 or (e.guid and (e.itemID or -1) or 0)
    end
    return out
end

local PLAYER, BAGS, BANK = 0x00100000, 0x00200000, 0x00400000
function E.GetItemLocations(setID)
    local out, s = {}, find(setID)
    if not s then return out end
    for slot = 1, SLOTS do
        local e = s.slots[slot] or {}
        if e.ignored then out[slot] = 1
        elseif not e.guid then out[slot] = 0
        else
            local where, a, b = locate(e.guid)
            if where == "equipped" then out[slot] = PLAYER + a
            elseif where == "bag" and a == -1 then out[slot] = BANK + 39 + b
            elseif where == "bag" and a >= 5 then out[slot] = BANK + BAGS + (a - 4) * 256 + b
            elseif where == "bag" then out[slot] = PLAYER + BAGS + a * 256 + b
            else out[slot] = -1 end
        end
    end
    return out
end

function E.CreateEquipmentSet(name, icon)
    name = valid_name(name)
    if name == "" or E.GetEquipmentSetID(name) then return end
    local d = db()
    local set = { id = d.nextID, name = name, icon = icon or "INV_Misc_QuestionMark" }
    d.nextID = d.nextID + 1
    snapshot(set)
    table.insert(d.sets, set)
    changed()
    return set.id
end

function E.SaveEquipmentSet(setID, icon)
    local s = find(setID)
    if not s then return end
    snapshot(s)
    if icon then s.icon = icon end
    buttons(setID, true)
    changed()
end

function E.ModifyEquipmentSet(setID, newName)
    local s = find(setID)
    newName = valid_name(newName)
    if not s or newName == "" then return end
    local other = E.GetEquipmentSetID(newName)
    if other and other ~= setID then return end
    s.name = newName
    buttons(setID, true)
    changed()
end

function E.DeleteEquipmentSet(setID)
    local _, i = find(setID)
    if i then table.remove(db().sets, i); buttons(setID, false); changed() end
end

function E.IgnoreSlotForSave(slot) ignoredForSave[slot] = true end
function E.UnignoreSlotForSave(slot) ignoredForSave[slot] = nil end
function E.IsSlotIgnoredForSave(slot) return ignoredForSave[slot] and true or false end
function E.ClearIgnoredSlotsForSave() ignoredForSave = {} end

local function locked(where, a, b)
    if where == "equipped" then return IsInventoryItemLocked(a) end
    if where == "bag" then
        local _, _, l = GetContainerItemInfo(a, b)
        return l
    end
end

function E.EquipmentSetContainsLockedItems(setID)
    local s = find(setID)
    if not s then return false end
    for slot = 1, SLOTS do
        local e = s.slots[slot] or {}
        if e.guid then
            local where, a, b = locate(e.guid)
            if where and locked(where, a, b) then return true end
        end
    end
    return false
end

-- The swap: one move at a time, the next once nothing is locked.
local pending, failed
local function free_bag_slot()
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            if not GetContainerItemLink(bag, slot) then return bag, slot end
        end
    end
end

local function any_locked()
    for slot = 1, SLOTS do
        if IsInventoryItemLocked(slot) then return true end
    end
    for _, bag in ipairs(bag_list()) do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            local _, _, l = GetContainerItemInfo(bag, slot)
            if l then return true end
        end
    end
end

local swapper = CreateFrame("Frame")
swapper:Hide()
swapper:SetScript("OnUpdate", function()
    if any_locked() or CursorHasItem() then return end
    local step = table.remove(pending, 1)
    if not step then
        swapping = false
        this:Hide()
        if __classicapi_fire then __classicapi_fire("EQUIPMENT_SWAP_FINISHED", not failed, pending.setID) end
        return
    end
    if step.guid then
        local where, a, b = locate(step.guid)
        if where == "bag" then
            PickupContainerItem(a, b)
            PickupInventoryItem(step.slot)
        elseif where == "equipped" and a ~= step.slot then
            PickupInventoryItem(a)
            PickupInventoryItem(step.slot)
        end
    else
        if GetInventoryItemLink("player", step.slot) then
            local bag, slot = free_bag_slot()
            if bag then
                PickupInventoryItem(step.slot)
                PickupContainerItem(bag, slot)
            else
                failed = true
                UIErrorsFrame:AddMessage(ERR_EQUIPMENT_MANAGER_BAGS_FULL or "Your bags are full.", 1, 0.1, 0.1)
            end
        end
    end
end)

function E.UseEquipmentSet(setID)
    local s = find(setID)
    if not s then return false end
    if swapping or CursorHasItem() then
        UIErrorsFrame:AddMessage(ERR_CLIENT_LOCKED_OUT or "You can't do that right now.", 1, 0.1, 0.1)
        return false
    end
    local inCombat = UnitAffectingCombat("player")
    pending, failed = { setID = setID }, false
    local warnedCombat, warnedMissing
    for slot = 1, SLOTS do
        local e = s.slots[slot] or {}
        if not e.ignored then
            local current = __classicapi_item_guid(nil, slot)
            if current ~= e.guid then
                if inCombat and not WEAPON_SLOTS[slot] then
                    if not warnedCombat then
                        warnedCombat = true
                        UIErrorsFrame:AddMessage(format(ERR_EQUIPMENT_MANAGER_COMBAT_SWAP_S or "%s", s.name), 1, 0.1, 0.1)
                    end
                elseif e.guid and not locate(e.guid) then
                    if not warnedMissing then
                        warnedMissing = true
                        UIErrorsFrame:AddMessage(format(ERR_EQUIPMENT_MANAGER_MISSING_ITEM_S or "%s", s.name), 1, 0.1, 0.1)
                    end
                else
                    table.insert(pending, { slot = slot, guid = e.guid })
                end
            end
        end
    end
    swapping = true
    if __classicapi_fire then __classicapi_fire("EQUIPMENT_SWAP_PENDING", setID) end
    swapper:Show()
    return true
end

-- What a set's button and the cursor ask (equipmentset/Action.cpp): its name and icon path, and
-- whether it can be put on now.
function __classicapi_set_info(setID)
    local s = find(setID)
    if not s then return nil end
    local _, _, base = string.find(tostring(s.icon), "([^\\/]*)$")
    return s.name, "Interface\\Icons\\" .. base
end

function __classicapi_set_usable(setID)
    local s = find(setID)
    if not s or not E.CanUseEquipmentSets() then return false end
    if not any_locked() then return true end
    for slot = 1, SLOTS do
        if not (s.slots[slot] or {}).ignored and IsInventoryItemLocked(slot) then return false end
    end
    return not E.EquipmentSetContainsLockedItems(setID)
end

function E.PickupEquipmentSet(setID)
    local id = tonumber(setID)
    if not id then error("Usage: C_EquipmentSet.PickupEquipmentSet(setID)", 2) end
    if id >= 1 then __classicapi_pickup_set(math.floor(id)) end
end

-- A button whose set is gone is emptied once the character's sets are read.
local entering = CreateFrame("Frame")
entering:RegisterEvent("PLAYER_ENTERING_WORLD")
entering:SetScript("OnEvent", function()
    if __classicapi_live_sets then __classicapi_live_sets(E.GetEquipmentSetIDs()) end
end)
