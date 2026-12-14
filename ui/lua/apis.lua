-- More of ClassicAPI's later-client namespaces, over 1.12's own calls: addons, containers, items,
-- merchant, reputation, spellbook, curves. Where 1.12 has no way to know an answer the call
-- answers what the later client answers for "nothing" (nil, false, an empty list).

local function ns(name)
    local t = _G[name] or {}
    _G[name] = t
    return t
end
local function def(t, key, f)
    if t[key] == nil then t[key] = f end
end

local function item_id_of(link)
    if type(link) == "number" then return link end
    if type(link) ~= "string" then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id) or tonumber(link)
end

-- __classicapi_item_class(id) -> class, subclass, inventoryType, itemLevel, maxCount, quality
local function template(id)
    if not id then return end
    return __classicapi_item_class(id)
end

-- ── C_AddOns ─────────────────────────────────────────────────────────────────────────────────
local A = ns("C_AddOns")
def(A, "GetAddOnName", function(i) return (GetAddOnInfo(i)) end)
def(A, "DoesAddOnExist", function(a)
    local ok, name = pcall(GetAddOnInfo, a)
    return ok and name ~= nil
end)

-- ── C_ChatBubbles ────────────────────────────────────────────────────────────────────────────
def(ns("C_ChatBubbles"), "GetAllChatBubbles", function() return {} end)

-- ── Item locations ({ equipmentSlotIndex = n } or { bagID = b, slotIndex = s }) ─────────────────
local function link_at(loc)
    if type(loc) ~= "table" then return nil end
    if loc.equipmentSlotIndex then return GetInventoryItemLink("player", loc.equipmentSlotIndex) end
    if loc.bagID and loc.slotIndex then return GetContainerItemLink(loc.bagID, loc.slotIndex) end
    if loc.GetEquipmentSlot and loc:GetEquipmentSlot() then
        return GetInventoryItemLink("player", loc:GetEquipmentSlot())
    end
    if loc.GetBagAndSlot then
        local b, s = loc:GetBagAndSlot()
        if b and s then return GetContainerItemLink(b, s) end
    end
end

-- ── C_Container ──────────────────────────────────────────────────────────────────────────────
local C = ns("C_Container")
def(C, "GetContainerItemInfo", function(bag, slot)
    local texture, count, locked, quality, readable = GetContainerItemInfo(bag, slot)
    if not texture then return nil end
    local link = GetContainerItemLink(bag, slot)
    local id = item_id_of(link)
    local name = link and (GetItemInfo(id)) or nil
    if not quality or quality < 0 then
        local _, _, q = GetItemInfo(id or 0)
        quality = q or select(6, template(id)) or -1
    end
    return {
        iconFileID = texture,
        stackCount = count or 1,
        isLocked = locked and true or false,
        quality = quality,
        isReadable = readable and true or false,
        hasLoot = false,
        hyperlink = link,
        isFiltered = __classicapi_item_filtered(bag, slot),
        hasNoValue = false,
        itemID = id,
        isBound = false,
    }
end)
-- The uses left (container/Charges.cpp): a charged item's charges times its stack, else its stack;
-- nil for an empty slot.
def(C, "GetContainerItemCharges", function(bag, slot)
    if type(bag) ~= "number" or type(slot) ~= "number" then
        error("Usage: C_Container.GetContainerItemCharges(containerIndex, slotIndex)", 2)
    end
    local charges, count = __classicapi_bag_charges(bag, slot)
    if not charges then return nil end
    return count * (charges < 0 and -charges or 1)
end)
def(C, "IsContainerItemOpenable", function() return false, false end)
def(C, "GetContainerNumSlots", GetContainerNumSlots)
def(C, "GetContainerItemLink", GetContainerItemLink)
def(C, "GetContainerItemID", function(bag, slot) return item_id_of(GetContainerItemLink(bag, slot)) end)
def(C, "PickupContainerItem", PickupContainerItem)
def(C, "UseContainerItem", UseContainerItem)
def(C, "MoveItem", function(fromBag, fromSlot, toBag, toSlot)
    if CursorHasItem() then return end
    PickupContainerItem(fromBag, fromSlot)
    PickupContainerItem(toBag, toSlot)
end)
def(C, "SortBags", function()
    UIErrorsFrame:AddMessage("Bag sorting is not available in this client yet.", 1, 0.1, 0.1)
end)
def(C, "SortBankBags", C.SortBags)

-- ── C_Item ───────────────────────────────────────────────────────────────────────────────────
local I = ns("C_Item")
def(I, "GetItemNameByID", function(item) return (GetItemInfo(item_id_of(item) or 0)) end)
def(I, "GetItemInventoryType", function(loc)
    local _, _, inv = template(item_id_of(link_at(loc)))
    return inv
end)
def(I, "GetItemInventoryTypeByID", function(item)
    local _, _, inv = template(item_id_of(item))
    return inv
end)
def(I, "GetCurrentItemLevel", function(loc)
    local _, _, _, lvl = template(item_id_of(link_at(loc)))
    return lvl
end)
def(I, "GetDetailedItemLevelInfo", function(item)
    local _, _, _, lvl = template(item_id_of(item))
    return lvl, nil, lvl
end)
def(I, "GetItemQuality", function(loc)
    local id = item_id_of(link_at(loc))
    if not id then return nil end
    local _, _, q = GetItemInfo(id)
    return q or select(6, template(id))
end)
def(I, "GetItemUniquenessByID", function(item)
    local _, _, _, _, maxCount = template(item_id_of(item))
    return maxCount
end)
def(I, "GetStackCount", function() return 0 end)
def(I, "GetItemSetInfo", function() return { name = "", bonuses = {} } end)
def(I, "IsEquippedItem", function(item)
    local id = item_id_of(item)
    if not id and type(item) == "string" then
        for slot = 0, 19 do
            local link = GetInventoryItemLink("player", slot)
            if link and GetItemInfo(item_id_of(link)) == item then return true end
        end
        return false
    end
    for slot = 0, 19 do
        if item_id_of(GetInventoryItemLink("player", slot)) == id then return true end
    end
    return false
end)
def(I, "DoesItemExist", function(loc) return link_at(loc) ~= nil end)
def(I, "GetItemID", function(loc) return item_id_of(link_at(loc)) end)
def(I, "GetItemLink", function(loc) return link_at(loc) end)

-- ── C_CreatureInfo.GetCreatureID(guid) ───────────────────────────────────────────────────────
-- A creature or pet guid (0xF130 / 0xF140) carries its entry in hex digits 5-10.
def(ns("C_CreatureInfo"), "GetCreatureID", function(guid)
    if type(guid) ~= "string" or string.len(guid) ~= 18 then return nil end
    local high = string.upper(string.sub(guid, 3, 6))
    if high ~= "F130" and high ~= "F140" and high ~= "F150" then return nil end
    return tonumber(string.sub(guid, 7, 12), 16)
end)

-- ── C_MerchantFrame ──────────────────────────────────────────────────────────────────────────
local M = ns("C_MerchantFrame")
def(M, "GetBuybackItemID", function(i) return item_id_of(GetBuybackItemLink(i)) end)
local function junk()
    local out = {}
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            local link = GetContainerItemLink(bag, slot)
            if link and string.find(link, "|cff9d9d9d", 1, true) then
                table.insert(out, { bag, slot })
            end
        end
    end
    return out
end
def(M, "GetNumJunkItems", function() return table.getn(junk()) end)
do
    local queue, seller = {}, nil
    def(M, "SellAllJunkItems", function()
        queue = junk()
        if not seller then
            seller = CreateFrame("Frame")
            seller:SetScript("OnUpdate", function()
                local next_item = table.remove(queue, 1)
                if not next_item or not MerchantFrame or not MerchantFrame:IsVisible() then
                    queue = {}
                    this:Hide()
                    return
                end
                UseContainerItem(next_item[1], next_item[2])
            end)
        end
        seller:Show()
    end)
end

-- ── C_NamePlate, C_NewItems, maps ────────────────────────────────────────────────────────────
-- C_NamePlate is units2.rs.
local N = ns("C_NewItems")
def(N, "IsNewItem", function() return false end)
def(N, "ClearAll", function() end)
def(N, "RemoveNewItem", function() end)
-- C_Map's zone reads and C_MapExplorationInfo are ui/map.rs.

-- ── C_PaperDollInfo.GetInventorySlotInfoForInvSlot(slot) -> slot, texture, checkRelic, name ───
do
    local names = { "HEADSLOT", "NECKSLOT", "SHOULDERSLOT", "SHIRTSLOT", "CHESTSLOT", "WAISTSLOT",
        "LEGSSLOT", "FEETSLOT", "WRISTSLOT", "HANDSSLOT", "FINGER0SLOT", "FINGER1SLOT",
        "TRINKET0SLOT", "TRINKET1SLOT", "BACKSLOT", "MAINHANDSLOT", "SECONDARYHANDSLOT",
        "RANGEDSLOT", "TABARDSLOT" }
    names[0] = "AMMOSLOT"
    def(ns("C_PaperDollInfo"), "GetInventorySlotInfoForInvSlot", function(slot)
        local name = names[slot]
        if not name then return nil end
        local id, texture = GetInventorySlotInfo(name)
        return id, texture, false, name
    end)
end

-- ── C_PlayerInfo ─────────────────────────────────────────────────────────────────────────────
local P = ns("C_PlayerInfo")
def(P, "CanUseItem", function(item)
    local id = item_id_of(item)
    if not id or id == 0 then return false end
    return __classicapi_can_use_item(id)
end)
def(P, "UnitPosition", function(unit)
    if UnitPosition then return UnitPosition(unit) end
end)

-- ── C_Reputation ─────────────────────────────────────────────────────────────────────────────
-- The by-ID members and FactionData tables are ui/reputation.rs.
def(ns("C_Reputation"), "GetNumFactions", GetNumFactions)

-- ── C_SpellBook ──────────────────────────────────────────────────────────────────────────────
local B = ns("C_SpellBook")
def(B, "GetSpellBookItemInfo", function(index, bank)
    local book = (bank == 1) and "pet" or "spell"
    local name, rank = GetSpellName(index, book)
    if not name then return nil end
    local id = __nampower_id and __nampower_id(name, rank or "") or nil
    return {
        name = name, subName = rank or "", iconID = GetSpellTexture(index, book),
        itemType = (Enum.SpellBookItemType and Enum.SpellBookItemType.Spell) or 1,
        spellID = id, actionID = id, isPassive = IsSpellPassive and IsSpellPassive(index, book) and true or false,
        isOffSpec = false, skillLineIndex = 0,
    }
end)
def(B, "GetSpellBookItemName", function(index, bank)
    return GetSpellName(index, (bank == 1) and "pet" or "spell")
end)
def(B, "GetPlayerSpellsByAura", function() return {} end)

-- ── C_Spell extras ───────────────────────────────────────────────────────────────────────────
local S = ns("C_Spell")
def(S, "CastAtUnit", function(spell, unit)
    if type(spell) == "number" then spell = S.GetSpellName(spell) end
    if spell then CastSpellByName(spell, unit) end
end)
def(S, "CancelSpellByID", function(id)
    for i = 1, 32 do
        local aura = C_UnitAuras.GetAuraDataByIndex("player", i, "HELPFUL")
        if not aura then return end
        if aura.spellId == id then
            local index = GetPlayerBuff(i - 1, "HELPFUL")
            if index and index >= 0 then CancelPlayerBuff(index) end
            return
        end
    end
end)
def(S, "GetSpellEffectInfo", function() return nil end)

-- ── C_CurveUtil ──────────────────────────────────────────────────────────────────────────────
-- A curve through points: Linear (0) between neighbours, Step (1) holding the left one, Cubic (2)
-- Catmull-Rom through them. Outside the points it holds the end value.
Enum.LuaCurveType = Enum.LuaCurveType or { Linear = 0, Step = 1, Cubic = 2 }
do
    local Curve = {}
    local meta = { __index = Curve }
    function Curve:SetType(kind) self.kind = kind end
    function Curve:GetType() return self.kind end
    function Curve:ClearPoints() self.xs, self.ys = {}, {} end
    function Curve:AddPoint(x, y)
        local xs, ys = self.xs, self.ys
        local i = table.getn(xs) + 1
        while i > 1 and xs[i - 1] > x do
            xs[i], ys[i] = xs[i - 1], ys[i - 1]
            i = i - 1
        end
        xs[i], ys[i] = x, y
    end
    function Curve:GetPointCount() return table.getn(self.xs) end
    function Curve:Evaluate(x)
        local xs, ys = self.xs, self.ys
        local n = table.getn(xs)
        if n == 0 then return 0 end
        if x <= xs[1] then return ys[1] end
        if x >= xs[n] then return ys[n] end
        local i = 1
        while xs[i + 1] < x do i = i + 1 end
        local x0, x1, y0, y1 = xs[i], xs[i + 1], ys[i], ys[i + 1]
        local t = (x1 > x0) and (x - x0) / (x1 - x0) or 0
        if self.kind == 1 then return y0 end
        if self.kind == 2 then
            local p0 = ys[i - 1] or y0
            local p3 = ys[i + 2] or y1
            local t2, t3 = t * t, t * t * t
            return 0.5 * ((2 * y0) + (-p0 + y1) * t + (2 * p0 - 5 * y0 + 4 * y1 - p3) * t2
                + (-p0 + 3 * y0 - 3 * y1 + p3) * t3)
        end
        return y0 + (y1 - y0) * t
    end
    def(ns("C_CurveUtil"), "CreateCurve", function()
        return setmetatable({ kind = 0, xs = {}, ys = {} }, meta)
    end)
end

-- UnitIsFeignDeath(unit): a hunter under Feign Death (its buff icon).
UnitIsFeignDeath = UnitIsFeignDeath or function(unit)
    if not UnitIsPlayer(unit) then return false end
    local _, class = UnitClass(unit)
    if class ~= "HUNTER" then return false end
    for i = 1, 32 do
        local texture = UnitBuff(unit, i)
        if not texture then return false end
        if string.find(texture, "FeignDeath", 1, true) then return true end
    end
    return false
end

-- IsSpellKnown(spellID [, isPet]): the id is in the player's (or pet's) spellbook. The book is
-- read once per SPELLS_CHANGED.
do
    local known = {}
    local stale = { spell = true, pet = true }
    local f = CreateFrame("Frame")
    f:RegisterEvent("SPELLS_CHANGED")
    f:RegisterEvent("LEARNED_SPELL_IN_TAB")
    f:RegisterEvent("PET_BAR_UPDATE")
    f:SetScript("OnEvent", function() stale.spell = true; stale.pet = true end)
    local function book(kind)
        if stale[kind] then
            local ids = {}
            local i = 1
            while true do
                local name, rank = GetSpellName(i, kind)
                if not name then break end
                local id = __nampower_id and __nampower_id(name, rank or "")
                if id then ids[id] = true end
                i = i + 1
            end
            known[kind] = ids
            stale[kind] = false
        end
        return known[kind]
    end
    IsSpellKnown = IsSpellKnown or function(id, isPet)
        return book(isPet and "pet" or "spell")[tonumber(id) or 0] and true or false
    end
    IsPlayerSpell = IsPlayerSpell or function(id) return IsSpellKnown(id) end
    def(ns("C_SpellBook"), "IsSpellKnown", function(id, bank) return IsSpellKnown(id, bank == 1) end)
end

-- Totems: the slot numbers, and no totems (1.12 sends no totem state).
FIRE_TOTEM_SLOT = FIRE_TOTEM_SLOT or 1
EARTH_TOTEM_SLOT = EARTH_TOTEM_SLOT or 2
WATER_TOTEM_SLOT = WATER_TOTEM_SLOT or 3
AIR_TOTEM_SLOT = AIR_TOTEM_SLOT or 4
MAX_TOTEMS = MAX_TOTEMS or 4
-- GetTotemInfo is totems.lua.
GetTotemTimeLeft = GetTotemTimeLeft or function() return 0 end

-- ── ItemLocation and Item ────────────────────────────────────────────────────────────────────
-- The later clients' item objects. An item whose record is not cached yet is asked for and
-- polled until it is, which is how ContinueOnItemLoad waits.
ItemLocationMixin = ItemLocationMixin or {}
do
    local L = ItemLocationMixin
    function L:Clear() self.bagID, self.slotIndex, self.equipmentSlotIndex = nil, nil, nil end
    function L:SetBagAndSlot(bag, slot) self:Clear(); self.bagID, self.slotIndex = bag, slot end
    function L:GetBagAndSlot() return self.bagID, self.slotIndex end
    function L:SetEquipmentSlot(slot) self:Clear(); self.equipmentSlotIndex = slot end
    function L:GetEquipmentSlot() return self.equipmentSlotIndex end
    function L:IsEquipmentSlot() return self.equipmentSlotIndex ~= nil end
    function L:IsBagAndSlot() return self.bagID ~= nil and self.slotIndex ~= nil end
    function L:HasAnyLocation() return self:IsEquipmentSlot() or self:IsBagAndSlot() end
    function L:IsValid() return self:HasAnyLocation() end
    function L:IsEqualToBagAndSlot(bag, slot) return self.bagID == bag and self.slotIndex == slot end
    function L:IsEqualToEquipmentSlot(slot) return self.equipmentSlotIndex == slot end
    function L:IsEqualTo(other)
        return other ~= nil and self.bagID == other.bagID and self.slotIndex == other.slotIndex
            and self.equipmentSlotIndex == other.equipmentSlotIndex
    end
end
ItemLocation = ItemLocation or {}
function ItemLocation:CreateEmpty() return CreateFromMixins(ItemLocationMixin) end
function ItemLocation:CreateFromBagAndSlot(bag, slot)
    local l = CreateFromMixins(ItemLocationMixin); l:SetBagAndSlot(bag, slot); return l
end
function ItemLocation:CreateFromEquipmentSlot(slot)
    local l = CreateFromMixins(ItemLocationMixin); l:SetEquipmentSlot(slot); return l
end

ItemMixin = ItemMixin or {}
do
    local M = ItemMixin
    local waiting = {}          -- { item, callback, deadline }
    local poller
    local function poll()
        local now = GetTime()
        for i = table.getn(waiting), 1, -1 do
            local w = waiting[i]
            if w.cancelled then
                table.remove(waiting, i)
            elseif w.item:IsItemDataCached() then
                table.remove(waiting, i)
                local ok, err = pcall(w.callback)
                if not ok and geterrorhandler then geterrorhandler()(err) end
            elseif now > w.deadline then
                table.remove(waiting, i)
            end
        end
        if table.getn(waiting) == 0 then this:Hide() end
    end
    local function wait(item, callback)
        local w = { item = item, callback = callback, deadline = GetTime() + 30 }
        table.insert(waiting, w)
        if not poller then
            poller = CreateFrame("Frame")
            poller:SetScript("OnUpdate", poll)
        end
        poller:Show()
        return w
    end

    function M:GetItemLocation() return self.itemLocation end
    function M:HasItemLocation() return self.itemLocation ~= nil end
    function M:GetItemLink()
        if self.itemLink then return self.itemLink end
        local loc = self.itemLocation
        if loc then
            if loc:IsEquipmentSlot() then return GetInventoryItemLink("player", loc:GetEquipmentSlot()) end
            if loc:IsBagAndSlot() then return GetContainerItemLink(loc:GetBagAndSlot()) end
        end
        if self.itemID then
            local _, link = C_Item.GetItemInfo(self.itemID)
            return link
        end
    end
    function M:GetItemID() return self.itemID or item_id_of(self:GetItemLink()) end
    function M:IsItemEmpty() return self:GetItemID() == nil end
    function M:IsItemDataCached()
        local id = self:GetItemID()
        return id ~= nil and GetItemInfo(id) ~= nil
    end
    function M:IsDataEvictable() return false end
    function M:GetItemName() local id = self:GetItemID(); return id and (GetItemInfo(id)) end
    function M:GetItemIcon()
        local id = self:GetItemID()
        if not id then return nil end
        local _, _, _, _, _, _, _, _, texture = GetItemInfo(id)
        return texture
    end
    function M:GetItemQuality()
        local id = self:GetItemID()
        if not id then return nil end
        local _, _, q = GetItemInfo(id)
        return q
    end
    function M:GetItemQualityColor()
        local r, g, b, hex = GetItemQualityColor(self:GetItemQuality() or 1)
        return { r = r, g = g, b = b, hex = hex, color = CreateColor and CreateColor(r, g, b) }
    end
    function M:GetCurrentItemLevel()
        local _, _, _, lvl = __classicapi_item_class(self:GetItemID() or 0)
        return lvl
    end
    function M:GetInventoryType()
        local _, _, inv = __classicapi_item_class(self:GetItemID() or 0)
        return inv
    end
    function M:GetInventoryTypeName()
        local id = self:GetItemID()
        if not id then return nil end
        local _, _, _, _, _, _, _, equipLoc = GetItemInfo(id)
        return equipLoc
    end
    function M:GetItemGUID()
        if self.itemGUID then return self.itemGUID end
        if self.itemLocation then return C_Item.GetItemGUID(self.itemLocation) end
    end
    local function in_control(self)
        local loc = self.itemLocation
        return loc and (loc:IsBagAndSlot() or loc:IsEquipmentSlot()) and C_Item.DoesItemExist(loc)
    end
    function M:IsItemLocked()
        return in_control(self) and C_Item.IsLocked(self.itemLocation) or false
    end
    function M:LockItem()
        if in_control(self) then C_Item.LockItem(self.itemLocation) end
    end
    function M:UnlockItem()
        if in_control(self) then C_Item.UnlockItem(self.itemLocation) end
    end
    function M:GetStaticBackingItem() return self:GetItemID() end
    function M:ContinueOnItemLoad(callback)
        if self:IsItemDataCached() then return callback() end
        if self:GetItemID() then GetItemInfo(self:GetItemID()) end
        wait(self, callback)
    end
    function M:ContinueWithCancelOnItemLoad(callback)
        if self:IsItemDataCached() then callback(); return function() end end
        local w = wait(self, callback)
        return function() w.cancelled = true end
    end
end
Item = Item or {}
local function new_item(fields)
    local it = CreateFromMixins(ItemMixin)
    for k, v in pairs(fields) do it[k] = v end
    return it
end
function Item:CreateFromItemID(id) return new_item({ itemID = tonumber(id) }) end
function Item:CreateFromItemLink(link) return new_item({ itemLink = link, itemID = item_id_of(link) }) end
function Item:CreateFromBagAndSlot(bag, slot)
    return new_item({ itemLocation = ItemLocation:CreateFromBagAndSlot(bag, slot) })
end
function Item:CreateFromEquipmentSlot(slot)
    return new_item({ itemLocation = ItemLocation:CreateFromEquipmentSlot(slot) })
end
function Item:CreateFromItemLocation(loc) return new_item({ itemLocation = loc }) end
function Item:CreateFromItemGUID() return new_item({}) end

-- The FrameXML colour tables (NORMAL_FONT_COLOR, RED_FONT_COLOR, ...) and RAID_CLASS_COLORS'
-- entries are ColorMixin objects in the later clients. FrameXML makes them after this runs, so a
-- new global whose name ends in _COLOR is given the mixin as it is set; one already set is given
-- it at PLAYER_LOGIN.
do
    local function colorize(t)
        if type(t) ~= "table" or t.GetRGB or type(t.r) ~= "number" then return end
        for k, v in pairs(ColorMixin) do if t[k] == nil then t[k] = v end end
        if t.a == nil then t.a = 1 end
    end
    local function colorize_all(t)
        if type(t) ~= "table" then return end
        for _, c in pairs(t) do colorize(c) end
    end
    local function visit(k, v)
        if type(k) ~= "string" or type(v) ~= "table" then return end
        if string.sub(k, -6) == "_COLOR" then
            colorize(v)
        elseif k == "RAID_CLASS_COLORS" or k == "ITEM_QUALITY_COLORS" or k == "ChatTypeInfo" then
            colorize_all(v)
        end
    end
    local G = getfenv(0)
    if getmetatable(G) == nil then
        setmetatable(G, { __newindex = function(t, k, v)
            visit(k, v)
            rawset(t, k, v)
        end })
    end
    local f = CreateFrame("Frame")
    f:RegisterEvent("PLAYER_LOGIN")
    f:SetScript("OnEvent", function()
        for k, v in pairs(G) do visit(k, v) end
    end)
end

IsModifierKeyDown = IsModifierKeyDown or function()
    return (IsShiftKeyDown() or IsControlKeyDown() or IsAltKeyDown()) and true or false
end

-- Per-addon memory: 1.12 counts only the whole VM (gcinfo), so each addon reads 0.
UpdateAddOnMemoryUsage = UpdateAddOnMemoryUsage or function() end
GetAddOnMemoryUsage = GetAddOnMemoryUsage or function() return 0 end
UpdateAddOnCPUUsage = UpdateAddOnCPUUsage or function() end
GetAddOnCPUUsage = GetAddOnCPUUsage or function() return 0 end

-- Script profiling (profile/Cpu.cpp, ScriptTime.cpp, FrameTime.cpp). Deviation: the DLL times
-- every call through Lua 5.0's debug hook while the `scriptProfile` cvar is 1; this port has no
-- hook, so every count reads as profiling off does there, 0 (the event signal count too, which
-- the DLL keeps either way). ClassicAPI_DebugTools' profiler reads that as "profiling off".
GetFunctionCPUUsage = GetFunctionCPUUsage or function(fn, includeSubroutines)
    if type(fn) ~= "function" then
        error("Usage: GetFunctionCPUUsage(function[, includeSubroutines])", 2)
    end
    return 0, 0
end
GetFrameCPUUsage = GetFrameCPUUsage or function(frame, includeChildren)
    if type(frame) ~= "table" then error("Usage: GetFrameCPUUsage(frame[, includeChildren])", 2) end
    if type(frame.GetObjectType) ~= "function" then
        error("GetFrameCPUUsage(): Couldn't find 'this' in frame object", 2)
    end
    local t = frame:GetObjectType()
    if t == "Texture" or t == "FontString" or t == "Font" then
        error("GetFrameCPUUsage(): Wrong object type, expected frame", 2)
    end
    return 0, 0
end
GetScriptCPUUsage = GetScriptCPUUsage or function() return 0 end
GetEventCPUUsage = GetEventCPUUsage or function() return 0, 0 end
ResetCPUUsage = ResetCPUUsage or function() end
GetSpellBonusHealing = GetSpellBonusHealing or function() return 0 end

-- Model:SetPortraitZoom(zoom): kept and read back; the camera does not move.
do
    for _, kind in ipairs({ "PlayerModel", "Model", "DressUpModel", "TabardModel" }) do
        local ok, m = pcall(CreateFrame, kind)
        local methods = ok and getmetatable(m) and getmetatable(m).__index
        if ok and m.Hide then m:Hide() end
        if type(methods) == "table" and not methods.SetPortraitZoom then
            methods.SetPortraitZoom = function(self, z) self.__portraitZoom = z end
            methods.GetPortraitZoom = function(self) return self.__portraitZoom or 0 end
            methods.SetCamDistanceScale = methods.SetCamDistanceScale or function() end
            methods.SetViewTranslation = methods.SetViewTranslation or function() end
        end
    end
end

-- A Slider's thumb has a place others can anchor to (pfUI skins a scroll bar by anchoring its
-- own knob to the thumb). benilla draws the thumb where the value puts it but gives the region no
-- points, so each slider whose thumb was asked for gets its thumb's points kept in step with the
-- value every frame it is shown.
do
    local ok, probe = pcall(CreateFrame, "Slider")
    local m = ok and getmetatable(probe) and getmetatable(probe).__index
    if ok and probe.Hide then probe:Hide() end
    if type(m) == "table" and m.GetThumbTexture and not m.__classicapi_thumbs then
        m.__classicapi_thumbs = true
        local floor, max = math.floor, math.max
        local sliders = setmetatable({}, { __mode = "k" })
        local thumbs = setmetatable({}, { __mode = "k" })
        local pending = setmetatable({}, { __mode = "k" })
        local stock = m.GetThumbTexture
        local ticker
        local function place(s, thumb)
            local lo, hi = s:GetMinMaxValues()
            local v = s:GetValue() or 0
            local f = (hi and lo and hi > lo) and (v - lo) / (hi - lo) or 0
            if f < 0 then f = 0 elseif f > 1 then f = 1 end
            local key
            if s.GetOrientation and s:GetOrientation() == "HORIZONTAL" then
                local x = f * max(0, (s:GetWidth() or 0) - (thumb:GetWidth() or 0))
                -- Negative integers distinguish horizontal from vertical (>= 0) with zero string alloc.
                key = -1 - floor(x * 10)
                if sliders[s] ~= key then
                    thumb:ClearAllPoints()
                    thumb:SetPoint("LEFT", s, "LEFT", x, 0)
                end
            else
                local y = f * max(0, (s:GetHeight() or 0) - (thumb:GetHeight() or 0))
                key = floor(y * 10)
                if sliders[s] ~= key then
                    thumb:ClearAllPoints()
                    thumb:SetPoint("TOP", s, "TOP", 0, -y)
                end
            end
            sliders[s] = key
        end
        local function syncNow(s)
            if sliders[s] == nil then return end
            local thumb = thumbs[s] or stock(s)
            if thumb then
                thumbs[s] = thumb
                place(s, thumb)
            end
        end
        -- One-shot deferred pass after layout-affecting calls (`Show`, `SetPoint`, `SetWidth`,
        -- etc.) so a slider whose size resolves on the next layout pass still seats its thumb,
        -- while steady-state frames pay zero OnUpdate cost.
        local function deferSync(s)
            if sliders[s] == nil then return end
            pending[s] = true
            if not ticker then
                ticker = CreateFrame("Frame")
                ticker:SetScript("OnUpdate", function()
                    local any = false
                    for s2 in pairs(pending) do
                        pending[s2] = nil
                        any = true
                        if s2:IsVisible() then
                            local thumb = thumbs[s2] or stock(s2)
                            if thumb then
                                thumbs[s2] = thumb
                                place(s2, thumb)
                            end
                        end
                    end
                    if not any or next(pending) == nil then
                        ticker:Hide()
                    end
                end)
            end
            ticker:Show()
        end
        local function hookImmediate(name)
            local orig = m[name]
            if not orig then return end
            m[name] = function(self, a, b, c, d, e)
                local r1, r2 = orig(self, a, b, c, d, e)
                if sliders[self] ~= nil then syncNow(self) end
                return r1, r2
            end
        end
        local function hookLayout(name)
            local orig = m[name]
            if not orig then return end
            m[name] = function(self, a, b, c, d, e)
                local r1, r2 = orig(self, a, b, c, d, e)
                if sliders[self] ~= nil then
                    syncNow(self)
                    deferSync(self)
                end
                return r1, r2
            end
        end
        hookImmediate("SetValue")
        hookImmediate("SetMinMaxValues")
        hookImmediate("SetOrientation")
        if m.SetThumbTexture then
            local origSetThumb = m.SetThumbTexture
            m.SetThumbTexture = function(self, a, b, c, d)
                local r1, r2 = origSetThumb(self, a, b, c, d)
                if sliders[self] ~= nil then
                    thumbs[self] = stock(self)
                    sliders[self] = false
                    syncNow(self)
                    deferSync(self)
                end
                return r1, r2
            end
        end
        hookLayout("SetWidth")
        hookLayout("SetHeight")
        hookLayout("Show")
        hookLayout("SetPoint")
        hookLayout("SetAllPoints")
        m.GetThumbTexture = function(self)
            local thumb = stock(self)
            if thumb then
                thumbs[self] = thumb
                if sliders[self] == nil then
                    sliders[self] = false
                    place(self, thumb)
                    deferSync(self)
                end
            end
            return thumb
        end
    end
end

-- UnitIsAFK(unit) / UnitIsDND(unit): the player's own flag off the system messages that set and
-- clear it; other units read false (1.12 sends no flag for them that this half can see).
do
    local away, busy = false, false
    local f = CreateFrame("Frame")
    f:RegisterEvent("CHAT_MSG_SYSTEM")
    f:SetScript("OnEvent", function()
        local msg = arg1 or ""
        local function starts(p) return p and string.sub(msg, 1, string.len(p)) == p end
        if starts(CLEARED_AFK) then away = false
        elseif starts(MARKED_AFK) or (MARKED_AFK_MESSAGE and starts(string.gsub(MARKED_AFK_MESSAGE, "%%s.*", ""))) then away = true
        elseif starts(CLEARED_DND) then busy = false
        elseif starts(MARKED_DND) then busy = true end
    end)
    UnitIsAFK = UnitIsAFK or function(unit) return UnitIsUnit(unit, "player") and away or false end
    UnitIsDND = UnitIsDND or function(unit) return UnitIsUnit(unit, "player") and busy or false end
end
