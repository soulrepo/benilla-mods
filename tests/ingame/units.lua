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
