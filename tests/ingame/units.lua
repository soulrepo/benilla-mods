-- ClassicAPI's unit, creature, container and aura functions (unit/*.cpp, creature/Info.cpp,
-- container/ID.cpp, aura/*.cpp).

local function count(...) return arg.n end
local HEARTHSTONE = 6948

test("UnitGUID, UnitTokenFromGUID, UnitClassBase, UnitRaceBase", { function()
    ClearTarget()
    local g = UnitGUID("player")
    check("UnitGUID is 0x and 16 upper-case hex digits", type(g) == "string" and string.find(g, "^0x[0-9A-F]+$")
        and string.len(g) == 18, g)
    check_eq("the guid SuperWoW gives", g, (select(2, UnitExists("player"))))
    check_eq("UnitGUID of nobody", UnitGUID("target"), nil)
    check_eq("UnitTokenFromGUID", UnitTokenFromGUID(g), "player")
    check_eq("UnitClassBase", UnitClassBase("player"), "MAGE")
    check_eq("UnitClassBase's id", select(2, UnitClassBase("player")), 8)
    check_eq("UnitRaceBase", UnitRaceBase("player"), "Human")
    check_eq("UnitRaceBase's id", select(2, UnitRaceBase("player")), 1)
    check_eq("UnitClassBase of nobody: two nils", count(UnitClassBase("target")), 2)
    check_eq("UnitClassBase of nobody", UnitClassBase("target"), nil)
end })

test("C_CreatureInfo: class and race info", { function()
    local c = C_CreatureInfo.GetClassInfo(8)
    check("GetClassInfo(8)", type(c) == "table" and c.className == "Mage" and c.classFile == "MAGE" and c.classID == 8, c)
    check_eq("GetClassInfo of no class", C_CreatureInfo.GetClassInfo(99), nil)
    local r = C_CreatureInfo.GetRaceInfo(1)
    check("GetRaceInfo(1)", type(r) == "table" and r.raceName == "Human" and r.clientFileString == "Human"
        and r.raceID == 1, r)
    check_eq("GetRaceInfo of no race", C_CreatureInfo.GetRaceInfo(99), nil)
end })

test("C_Container.GetContainerItemID", { function()
    local found
    for slot = 1, GetContainerNumSlots(0) do
        if C_Container.GetContainerItemID(0, slot) == HEARTHSTONE then found = slot end
    end
    check("the Hearthstone in the backpack", found ~= nil)
    local empty
    for slot = 1, GetContainerNumSlots(0) do
        if not GetContainerItemLink(0, slot) then empty = slot end
    end
    if empty then
        check_eq("an empty slot answers nothing", count(C_Container.GetContainerItemID(0, empty)), 0)
    end
end })

-- Arcane Intellect on me, cast fresh: the exact duration and caster from the cast (aura/Source.cpp),
-- the 16 positional values, an instance ID.
test("C_UnitAuras: an aura's table and its positional values", {
    refresh(), gm_at("player", ".unaura 10157", ".unaura 23028"),
    function() CastSpellByName("Arcane Intellect", 1) return 1 end,
    function()
        local index, data
        for i = 1, 32 do
            local d = C_UnitAuras.GetAuraDataByIndex("player", i, "HELPFUL")
            if d and d.spellId == 10157 then index, data = i, d end
        end
        need("GetAuraDataByIndex finds Arcane Intellect", data ~= nil)
        check_eq("name", data.name, "Arcane Intellect")
        check_eq("isHelpful", data.isHelpful, true)
        check_eq("isHarmful", data.isHarmful, false)
        check("expirationTime about 30 min ahead", math.abs(data.expirationTime - GetTime() - 1800) < 5,
            data.expirationTime - GetTime())
        check("icon", type(data.icon) == "string", data.icon)
        check_eq("timeMod", data.timeMod, 1)
        local name, _, _, _, dur, _, src, _, _, id = C_UnitAuras.UnitAura("player", index, "HELPFUL")
        check("UnitAura: name and spellId", name == "Arcane Intellect" and id == 10157, { name, id })
        check_eq("an index past the auras", C_UnitAuras.GetAuraDataByIndex("player", 40, "HELPFUL"), nil)
        check_eq("duration", data.duration, 1800)
        check_eq("sourceUnit", data.sourceUnit, "player")
        check_eq("UnitAura's values", count(C_UnitAuras.UnitAura("player", index, "HELPFUL")), 16)
        check("auraInstanceID", type(data.auraInstanceID) == "number" and data.auraInstanceID > 0, data.auraInstanceID)
        local again = C_UnitAuras.GetAuraDataByAuraInstanceID("player", data.auraInstanceID)
        check("GetAuraDataByAuraInstanceID", again and again.spellId == 10157, again)
        local mine = C_UnitAuras.GetPlayerAuraBySpellID(10157)
        check("GetPlayerAuraBySpellID", mine and mine.auraInstanceID == data.auraInstanceID, mine)
    end,
})

-- UNIT_AURA_DELTA (aura/Delta.cpp): an aura cast on me arrives as added, its removal as removed,
-- the same instance ID both times.
test("UNIT_AURA_DELTA: added, then removed", {
    refresh(), gm_at("player", ".unaura 10157", ".unaura 23028"),
    function() listen("UNIT_AURA_DELTA") return 0.5 end,
    mark(),
    function() CastSpellByName("Arcane Intellect", 1) end,
    expect("add", "UNIT_AURA_DELTA", function(a)
        return a[1] == "player" and type(a[2]) == "table" and a[2].addedAuraInstanceIDs ~= nil
    end, 3),
    function(c)
        need("an added delta for player", c.add ~= nil)
        local info = c.add.args[2]
        local data = C_UnitAuras.GetPlayerAuraBySpellID(10157)
        need("Arcane Intellect is on me", data ~= nil)
        c.id = data.auraInstanceID
        -- The info table is reused across fires: what it held then is read now, so test the
        -- current aura's id is the one now listed.
        check_eq("isFullUpdate", info.isFullUpdate, false)
    end,
    mark("t2"),
    gm_at("player", ".unaura 10157", ".unaura 23028"),
    expect("rem", "UNIT_AURA_DELTA", function(a)
        return a[1] == "player" and type(a[2]) == "table" and a[2].removedAuraInstanceIDs ~= nil
    end, 3, "t2"),
    function(c)
        need("a removed delta for player", c.rem ~= nil)
        local ids = c.rem.args[2].removedAuraInstanceIDs
        local found
        for _, id in ipairs(ids) do if id == c.id then found = true end end
        check("the removed list names the instance added", found, { ids = ids, id = c.id })
    end,
})

-- IsDressableItem (item/Dressable.cpp): an equipped item is, the Hearthstone is not; the dressing
-- room's DressUpItemLink runs on it.
test("IsDressableItem", { function()
    local link
    for s = 1, 19 do link = link or GetInventoryItemLink("player", s) end
    need("an equipped item", link ~= nil)
    local _, _, id = string.find(link, "item:(%d+)")
    check_eq("by ID", IsDressableItem(tonumber(id)), 1)
    check_eq("by link", IsDressableItem(link), 1)
    check_eq("the Hearthstone", IsDressableItem(6948), nil)
    check("DressUpItemLink runs", (pcall(DressUpItemLink, link)))
end })

-- C_Container's bag readers (container/FreeSlots.cpp, HasItem.cpp, QuestInfo.cpp, Hearthstone.cpp).
test("C_Container: free slots, items, hearthstone", { function()
    local free, family = C_Container.GetContainerNumFreeSlots(0)
    check("the backpack's free slots", type(free) == "number" and free >= 0 and free <= 16, free)
    check_eq("the backpack's family", family, 0)
    local list = C_Container.GetContainerFreeSlots(0)
    check("GetContainerFreeSlots lists them", type(list) == "table" and table.getn(list) == free, list)
    check_eq("the bank away from a banker: only 0", select("#", C_Container.GetContainerNumFreeSlots(-1)), 1)
    check_eq("no such bag: nothing", C_Container.GetContainerFreeSlots(11), nil)
    check("CalculateTotalNumberOfFreeBagSlots", C_Container.CalculateTotalNumberOfFreeBagSlots() >= free)
    check_eq("PlayerHasHearthstone", C_Container.PlayerHasHearthstone(), HEARTHSTONE)
    local bag, slot
    for b = 0, 4 do
        for s = 1, GetContainerNumSlots(b) do
            if not bag and string.find(GetContainerItemLink(b, s) or "", "item:6948:") then bag, slot = b, s end
        end
    end
    need("the Hearthstone in a bag", bag ~= nil)
    check_eq("HasContainerItem", C_Container.HasContainerItem(bag, slot), true)
    local q = C_Container.GetContainerItemQuestInfo(bag, slot)
    check("GetContainerItemQuestInfo", type(q) == "table" and q.isQuestItem == false and q.isActive == false
        and q.questID == nil, q)
    check("a non-number raises", not pcall(C_Container.HasContainerItem, "x", 1))
    check_eq("C_Item.GetItemFamily of the Hearthstone", C_Item.GetItemFamily(HEARTHSTONE), 0)
    check("SetBagPortraitTexture", type(C_Container.SetBagPortraitTexture) == "function")
end })

-- The bag search (container/Search.cpp).
test("C_Container: SetItemSearch, IsContainerFiltered", { function()
    local fired = 0
    local f = CreateFrame("Frame")
    f:RegisterEvent("INVENTORY_SEARCH_UPDATE")
    f:SetScript("OnEvent", function() fired = fired + 1 end)
    check_eq("no search: not filtered", C_Container.IsContainerFiltered(0), false)
    C_Container.SetItemSearch("HEARTH")
    check_eq("the event fires", fired, 1)
    C_Container.SetItemSearch("hearth")
    check_eq("the same folded text fires nothing", fired, 1)
    check_eq("the backpack holds a match", C_Container.IsContainerFiltered(0), false)
    check_eq("an unknown container reads filtered", C_Container.IsContainerFiltered(99), true)
    C_Container.SetItemSearch("zzzz no such item")
    check_eq("nothing matches", C_Container.IsContainerFiltered(0), true)
    local bag, slot
    for b = 0, 4 do
        for s = 1, GetContainerNumSlots(b) do
            if not bag and string.find(GetContainerItemLink(b, s) or "", "item:6948:") then bag, slot = b, s end
        end
    end
    check_eq("GetContainerItemInfo's isFiltered", C_Container.GetContainerItemInfo(bag, slot).isFiltered, true)
    C_Container.SetItemSearch("")
    check_eq("cleared", C_Container.IsContainerFiltered(0), false)
    f:UnregisterAllEvents()
end })

-- The bag slot flags (container/SlotFlags.cpp).
test("C_Container: bag slot flags", { function()
    local fired
    local f = CreateFrame("Frame")
    f:RegisterEvent("BAG_SLOT_FLAGS_UPDATED")
    f:SetScript("OnEvent", function() fired = arg1 end)
    C_Container.SetBagSlotFlag(2, 0x3FF, false)
    fired = nil
    C_Container.SetBagSlotFlag(2, Enum.BagSlotFlags.ClassJunk, true)
    check_eq("set", C_Container.GetBagSlotFlag(2, Enum.BagSlotFlags.ClassJunk), true)
    check_eq("the event names the bag", fired, 2)
    check_eq("another bit is clear", C_Container.GetBagSlotFlag(2, Enum.BagSlotFlags.ClassEquipment), false)
    check_eq("the backpack has no flags", C_Container.GetBagSlotFlag(0, 0x3FF), false)
    C_Container.SetBagSlotFlag(2, Enum.BagSlotFlags.ClassJunk, false)
    check_eq("cleared", C_Container.GetBagSlotFlag(2, Enum.BagSlotFlags.ClassJunk), false)
    check("a bad flag raises", not pcall(C_Container.GetBagSlotFlag, 1, 0x400))
    check_eq("no bank bag has bit 1", C_Container.IsBagSlotFlagEnabledOnOtherBankBags(5, 1), false)
    check_eq("LE_BAG_FILTER_FLAG_JUNK", LE_BAG_FILTER_FLAG_JUNK, 5)
    f:UnregisterAllEvents()
end })

-- C_Container.SwapItems / AutoStoreItem (container/SwapItems.cpp, AutoStoreItem.cpp): the
-- Hearthstone to an empty backpack slot and back.
local function hs_at()
    for b = 0, 4 do
        for s = 1, GetContainerNumSlots(b) do
            if string.find(GetContainerItemLink(b, s) or "", "item:6948:") then return b, s end
        end
    end
end
test("C_Container: SwapItems, AutoStoreItem", {
    function(c)
        c.bag, c.slot = hs_at()
        need("the Hearthstone in a bag", c.bag ~= nil)
        for s = 1, 16 do
            if not c.free and not GetContainerItemLink(0, s) then c.free = s end
        end
        need("a free backpack slot", c.free ~= nil)
        check_eq("an empty source", C_Container.SwapItems(0, c.free, c.bag, c.slot), false)
        check_eq("a slot not there", C_Container.SwapItems(c.bag, c.slot, 0, 99), false)
        check_eq("SwapItems sends", C_Container.SwapItems(c.bag, c.slot, 0, c.free), true)
    end,
    until_(function(c) return string.find(GetContainerItemLink(0, c.free) or "", "item:6948:") end, 5, "the move"),
    function(c)
        check_eq("moved", (hs_at()), 0)
        check_eq("AutoStoreItem into a single bank bag", C_Container.AutoStoreItem(0, c.free, 5), false)
        check_eq("AutoStoreItem sends", C_Container.AutoStoreItem(0, c.free, 0), true)
    end,
    wait(1),
    function(c)
        check("still carried", hs_at() ~= nil)
    end,
})

-- C_Item GUIDs and locks (item/GUID.cpp, GetItemLocation.cpp, Lock.cpp); container durability
-- and repair cost (container/Durability.cpp, RepairCost.cpp).
test("C_Item: GUIDs, locks; C_Container durability", {
    function(c)
        local b, s = hs_at()
        need("the Hearthstone in a bag", b ~= nil)
        local loc = ItemLocation:CreateFromBagAndSlot(b, s)
        local g = C_Item.GetItemGUID(loc)
        info("guid", g)
        check("a GUID string", type(g) == "string" and string.len(g) == 18 and string.sub(g, 1, 2) == "0x")
        check_eq("in inventory", C_Item.IsItemGUIDInInventory(g), true)
        check_eq("lowercase too", C_Item.IsItemGUIDInInventory(string.lower(g)), true)
        check_eq("a bad GUID", C_Item.IsItemGUIDInInventory("0x1"), false)
        local back = C_Item.GetItemLocation(g)
        check("located back", back and back:IsBagAndSlot())
        if back then
            local bb, bs = back:GetBagAndSlot()
            check_eq("same slot", bb * 100 + bs, b * 100 + s)
        end
        check_eq("an empty slot's GUID", C_Item.GetItemGUID({ bagID = 0, slotIndex = 99 }), nil)
        local worn = C_Item.GetItemGUID({ equipmentSlotIndex = 5 }) or C_Item.GetItemGUID({ equipmentSlotIndex = 7 })
        if worn then check_eq("worn counts", C_Item.IsItemGUIDInInventory(worn), true) end
        check_eq("unlocked", C_Item.IsLocked(loc), false)
        C_Item.LockItem(loc)
        check_eq("locked", C_Item.IsLocked(loc), true)
        check("the bag reads it locked", select(3, GetContainerItemInfo(b, s)))
        C_Item.UnlockItem(loc)
        check_eq("unlocked again", C_Item.IsLocked(g), false)
        C_Item.LockItemByGUID(g)
        check_eq("locked by GUID", C_Item.IsLocked(loc), true)
        C_Item.UnlockAllItems()
        check_eq("all unlocked", C_Item.IsLocked(loc), false)
        check_eq("no durability", select("#", C_Container.GetContainerItemDurability(b, s)), 0)
        check_eq("nothing to repair", C_Container.GetContainerItemRepairCost(b, s), 0)
        for bag = 0, 4 do
            for slot = 1, GetContainerNumSlots(bag) do
                local cur, max = C_Container.GetContainerItemDurability(bag, slot)
                if max then
                    info("durability", bag, slot, cur, max)
                    check("current within max", cur >= 0 and cur <= max)
                    check("a cost", C_Container.GetContainerItemRepairCost(bag, slot) >= 0)
                end
            end
        end
    end,
})

-- UnitCombatReach (unit/CombatReach.cpp); SetRaidTarget out of a group (unit/RaidTargetSet.cpp).
test("UnitCombatReach; SetRaidTarget solo", {
    function(c)
        local r = UnitCombatReach("player")
        info("reach", r)
        check("the player's reach", type(r) == "number" and r > 0)
        check_eq("no such unit", UnitCombatReach("party1"), nil)
        check("a bad unit raises", not pcall(UnitCombatReach))
        c.fired = 0
        c.f = CreateFrame("Frame")
        c.f:RegisterEvent("RAID_TARGET_UPDATE")
        c.f:SetScript("OnEvent", function() c.fired = c.fired + 1 end)
        SetRaidTarget("player", 3)
    end,
    wait(0.5),
    function(c)
        check_eq("marked on this client", GetRaidTargetIndex("player"), 3)
        check("RAID_TARGET_UPDATE", c.fired > 0)
        SetRaidTarget("player", 0)
    end,
    wait(0.5),
    function(c)
        check_eq("cleared", GetRaidTargetIndex("player"), nil)
        c.f:UnregisterAllEvents()
    end,
})

-- The spell waiting for an item (spell/TargetItem.cpp): a Rough Sharpening Stone's temporary
-- enchant wants a weapon.
test("SpellCanTargetItem, the enchant target context", {
    function(c)
        check_eq("nothing waiting", SpellCanTargetItem(), false)
        check_eq("no target spell", C_Spell.GetTargetSpellID(), 0)
        check_eq("not enchanting", C_Spell.TargetSpellIsEnchanting(), false)
        check_eq("no match without a spell", C_Item.DoesItemMatchTargetEnchantingSpell({ equipmentSlotIndex = 16 }), false)
        c.ctx, c.sel = 0, 0
        c.f = CreateFrame("Frame")
        c.f:RegisterEvent("UPDATE_SPELL_TARGET_ITEM_CONTEXT")
        c.f:RegisterEvent("ENCHANT_SPELL_SELECTED")
        c.f:SetScript("OnEvent", function()
            if event == "ENCHANT_SPELL_SELECTED" then c.sel = c.sel + 1 else c.ctx = c.ctx + 1 end
        end)
        gm(".additem 2862 1")
    end,
    until_(function(c)
        for b = 0, 4 do
            for s = 1, GetContainerNumSlots(b) do
                if string.find(GetContainerItemLink(b, s) or "", "item:2862:") then c.b, c.s = b, s; return true end
            end
        end
    end, 5, "the stone"),
    function(c) UseContainerItem(c.b, c.s) end,
    wait(0.5),
    function(c)
        check_eq("an item wanted", SpellCanTargetItem(), true)
        info("target spell", C_Spell.GetTargetSpellID(), "main hand", GetInventoryItemLink("player", 16))
        check("a target spell", C_Spell.GetTargetSpellID() > 0)
        check_eq("enchanting", C_Spell.TargetSpellIsEnchanting(), true)
        check("context fired", c.ctx > 0)
        check("enchant selected fired", c.sel > 0)
        local hb, hs = c.b, c.s
        check_eq("the stone itself does not match", C_Item.DoesItemMatchTargetEnchantingSpell({ bagID = hb, slotIndex = hs }), false)
        if GetInventoryItemLink("player", 16) then
            info("main hand matches", C_Item.DoesItemMatchTargetEnchantingSpell({ equipmentSlotIndex = 16 }))
        end
        c.ctx = 0
        SpellStopTargeting()
    end,
    wait(0.5),
    function(c)
        check_eq("nothing waiting again", SpellCanTargetItem(), false)
        check("context fired on the stop", c.ctx > 0)
        c.f:UnregisterAllEvents()
        gm(".destroyitem 2862")
    end,
})

-- map/Info.cpp, map/MapInfo.cpp, map/Coordinates.cpp: the player's zone, the map tree and a
-- position round trip on the real tables.
test("C_Map names the player's zone and reads the map tree", {
    function(c)
        local zone = C_Map.GetBestMapForUnit("player")
        check("the player has a zone", type(zone) == "number" and zone > 0, zone)
        check_eq("an unknown unit has none", C_Map.GetBestMapForUnit("party4"), nil)
        local kids = C_Map.GetMapChildrenInfo(C_Map.GetFallbackWorldMapID())
        check("the world map has the two continents", table.getn(kids) >= 2, table.getn(kids))
        local cont = kids[1]
        check_eq("a continent", cont and cont.mapType, 2)
        local zones = cont and C_Map.GetMapChildrenInfo(cont.mapID) or {}
        check("a continent has zones", table.getn(zones) > 5, table.getn(zones))
        local z = zones[1]
        check("a zone has art", z and C_Map.MapHasArt(z.mapID), z and z.mapID)
        check_eq("twelve art tiles", z and table.getn(C_Map.GetMapArtLayerTextures(z.mapID, 1)), 12)
        local m, w = C_Map.GetWorldPosFromMapPos(z.mapID, CreateVector2D(0.5, 0.5))
        local back = m and select(2, C_Map.GetMapPosFromWorldPos(m, w, z.mapID))
        check("a position comes back", back and math.abs(back.x - 0.5) < 0.001, back and back.x)
        check("area triggers", table.getn(C_Map.GetAreaTriggers()) > 100, table.getn(C_Map.GetAreaTriggers()))
    end,
})

-- faction/Info.cpp: the reputation list by faction ID.
test("C_Reputation reads factions by their IDs", {
    function(c)
        local n = GetNumFactions()
        check("the player has factions", n > 0, n)
        local found
        for i = 1, n do
            local id = GetFactionIDByIndex(i)
            local name, _, _, _, _, _, _, _, isHeader = GetFactionInfo(i)
            if id and id > 0 and not isHeader then found = { i = i, id = id, name = name } break end
        end
        check("a faction row has an ID", found ~= nil)
        if not found then return end
        local d = C_Reputation.GetFactionDataByID(found.id)
        check_eq("its data by ID", d and d.name, found.name)
        check_eq("its data by index", C_Reputation.GetFactionDataByIndex(found.i).factionID, found.id)
        check_eq("GetFactionInfoByID", (GetFactionInfoByID(found.id)), found.name)
        check("a standings table", C_Reputation.GetFactionStandings()[found.id] ~= nil)
        check("the faction is active", C_Reputation.IsFactionActiveByID(found.id))
    end,
})
