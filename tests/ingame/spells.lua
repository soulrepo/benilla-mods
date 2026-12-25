-- ClassicAPI's spell functions as spell/Info.cpp answers them.

local function count(...) return arg.n end
local FB1, FB11 = 116, 25304 -- Frostbolt rank 1, and rank 11, the book's highest

-- The caster's cost: 25 mana, less Frost Channeling's 5% a rank when the rig has it.
local function talent_rank(name)
    for tab = 1, GetNumTalentTabs() do
        for i = 1, GetNumTalents(tab) do
            local n, _, _, _, rank = GetTalentInfo(tab, i)
            if n == name then return rank end
        end
    end
    return 0
end
local function fb1_cost() return math.floor(25 * (1 - 0.05 * talent_rank("Frost Channeling")) + 0.5) end

test("GetSpellInfo: ten values", { function()
    local name, rank, icon, cost, funnel, power, cast, min, max, id = GetSpellInfo(FB1)
    check_eq("ten values", count(GetSpellInfo(FB1)), 10)
    check_eq("name", name, "Frostbolt")
    check_eq("rank", rank, "Rank 1")
    check("icon is a path", type(icon) == "string" and string.find(string.lower(icon), "interface") ~= nil, icon)
    check_eq("cost, the caster's", cost, fb1_cost())
    check_eq("isFunnel", funnel, false)
    check_eq("powerType mana", power, 0)
    -- The caster's effective cast time: 1.5 s less Improved Frostbolt's 0.5.
    check_eq("castTime in ms", cast, 1000)
    check("range from 0", min == 0 and type(max) == "number" and max >= 30, { min, max })
    check_eq("spellID", id, FB1)
end })

test("GetSpellInfo by name, by book slot, and of nothing", { function()
    local id = select(10, GetSpellInfo("Frostbolt"))
    check_eq("a name is its highest known rank", id, FB11)
    local slot = FindSpellBookSlotByID(FB11)
    check("FindSpellBookSlotByID", type(slot) == "number", { FindSpellBookSlotByID(FB11) })
    check_eq("FindSpellBookSlotByID's book", select(2, FindSpellBookSlotByID(FB11)), "spell")
    check_eq("GetSpellInfo(slot, book)", select(10, GetSpellInfo(slot, "spell")), FB11)
    check_eq("FindSpellBookSlotByID of a spell not known", FindSpellBookSlotByID(FB1 + 999990), nil)
    check_eq("an unknown id answers nothing", count(GetSpellInfo(999999)), 0)
end })

test("C_Spell: info table, name, texture, link", { function()
    local t = C_Spell.GetSpellInfo(FB1)
    need("C_Spell.GetSpellInfo is a table", type(t) == "table")
    check_eq("name", t.name, "Frostbolt")
    check_eq("rank", t.rank, "Rank 1")
    check_eq("spellID", t.spellID, FB1)
    check_eq("castTime", t.castTime, 1000)
    check_eq("cost, the caster's", t.cost, fb1_cost())
    check_eq("isFunnel", t.isFunnel, false)
    check("iconID and originalIconID are paths", type(t.iconID) == "string" and type(t.originalIconID) == "string",
        { t.iconID, t.originalIconID })
    check_eq("C_Spell.GetSpellInfo of nothing", C_Spell.GetSpellInfo(999999), nil)
    check_eq("C_Spell.GetSpellName", C_Spell.GetSpellName(FB1), "Frostbolt")
    check_eq("C_Spell.GetSpellName of nothing", C_Spell.GetSpellName(999999), nil)
    check_eq("C_Spell.GetSpellTexture gives two", count(C_Spell.GetSpellTexture(FB1)), 2)
    local link = "|cff71d5ff|Hspell:116:0|h[Frostbolt]|h|r"
    check_eq("GetSpellLink", GetSpellLink(FB1), link)
    check_eq("GetSpellLink's id", select(2, GetSpellLink(FB1)), FB1)
    check_eq("C_Spell.GetSpellLink gives one", count(C_Spell.GetSpellLink(FB1)), 1)
    check_eq("C_Spell.GetSpellLink", C_Spell.GetSpellLink(FB1), link)
end })

-- IsUsableSpell and C_Spell.IsSpellUsable (spell/Usable.cpp): the engine's usability walk on a
-- known spell, nothing for one the player does not know.
test("IsUsableSpell", { function()
    local usable, nomana = IsUsableSpell(FB11)
    check_eq("a known spell at full mana", usable, 1)
    check_eq("its noMana", nomana, nil)
    check_eq("two values", count(IsUsableSpell(FB11)), 2)
    local slot = FindSpellBookSlotByID(FB11)
    check_eq("by book slot", IsUsableSpell(slot, "spell"), 1)
    check_eq("a spell not known (Heroic Strike)", IsUsableSpell(78), nil)
    check("a non-number raises", not pcall(IsUsableSpell, "Frostbolt"))
    local ok, low = C_Spell.IsSpellUsable("Frostbolt")
    check("C_Spell.IsSpellUsable by name", ok == true and low == false, { ok, low })
    check_eq("C_Spell.IsSpellUsable of a spell not known", C_Spell.IsSpellUsable(78), false)
end })

-- IsHarmfulSpell / IsHelpfulSpell (spell/Info.cpp): by the effects' implicit targets.
test("IsHarmfulSpell, IsHelpfulSpell", { function()
    check_eq("Frostbolt is harmful", IsHarmfulSpell(FB1), true)
    check_eq("Frostbolt is not helpful", IsHelpfulSpell(FB1), false)
    check_eq("Arcane Intellect is helpful", IsHelpfulSpell(1459), true)
    check_eq("Arcane Intellect is not harmful", IsHarmfulSpell(1459), false)
    check_eq("by name", IsHarmfulSpell("Frostbolt"), true)
    check_eq("C_Spell.IsSpellHarmful", C_Spell.IsSpellHarmful(FB1), true)
    check_eq("C_Spell.IsSpellHelpful", C_Spell.IsSpellHelpful(1459), true)
    check_eq("no spell", IsHarmfulSpell(0), false)
end })

-- SpellHasRange (spell/HasRange.cpp) and GetSpellRadius (spell/Radius.cpp).
test("SpellHasRange, GetSpellRadius", { function()
    check_eq("Frostbolt has range", C_Spell.SpellHasRange(FB1), true)
    check_eq("Arcane Explosion has none", C_Spell.SpellHasRange(1449), false)
    check_eq("by book slot", SpellHasRange(FindSpellBookSlotByID(FB11), "spell"), true)
    check_eq("a non-number slot", SpellHasRange("x"), false)
    local base, modified = C_Spell.GetSpellRadius(1449)
    check_eq("Arcane Explosion's radius", base, 10)
    check("its modified radius", type(modified) == "number" and modified >= base, modified)
    check_eq("Frostbolt has no radius", count(C_Spell.GetSpellRadius(FB1)), 0)
end })

-- The level readers (spell/Level.cpp).
test("GetSpellRequiredTargetLevel, GetSpellLevelInfo", { function()
    check_eq("Arcane Intellect rank 5 (level 56)", GetSpellRequiredTargetLevel(10157), 46)
    check_eq("Arcane Intellect rank 1", GetSpellRequiredTargetLevel(1459), 0)
    check_eq("Frostbolt, not an aura", C_Spell.GetSpellRequiredTargetLevel(FB11), 0)
    check_eq("no spell", GetSpellRequiredTargetLevel(0), nil)
    local spell, base = C_Spell.GetSpellLevelInfo(FB1)
    check("Frostbolt rank 1 is level 4", spell == 4 and base == 4, { spell, base })
    check_eq("C_SpellBook.GetSpellLevelLearned", C_SpellBook.GetSpellLevelLearned(FB1), 4)
end })

-- The spellbook slot tests (spell/SlotTests.cpp).
test("IsAttackSpell, IsConsumableSpell", { function()
    check_eq("Attack", IsAttackSpell("Attack"), true)
    check_eq("Frostbolt", IsAttackSpell("Frostbolt"), false)
    check_eq("Frostbolt with a rank", IsAttackSpell("Frostbolt", "Rank 1"), false)
    check_eq("a name not in the book: nothing", count(IsAttackSpell("No Such Spell")), 0)
    check("a table raises", not pcall(IsAttackSpell, {}))
    check_eq("Arcane Brilliance takes Arcane Powder", IsConsumableSpell(23028), true)
    check_eq("Frostbolt takes nothing", IsConsumableSpell(FB1), false)
end })

-- The expansion checks (expansion/Level.cpp).
test("Expansion levels", { function()
    check_eq("GetExpansionLevel", GetExpansionLevel(), 0)
    check_eq("GetAccountExpansionLevel", GetAccountExpansionLevel(), 0)
    check_eq("GetClassicExpansionLevel", GetClassicExpansionLevel(), 0)
    check_eq("GetMaxPlayerLevel", GetMaxPlayerLevel(), 60)
    check_eq("ClassicExpansionAtLeast(0)", ClassicExpansionAtLeast(0), true)
    check_eq("ClassicExpansionAtLeast(1)", ClassicExpansionAtLeast(1), false)
    check_eq("ClassicExpansionAtMost(0)", ClassicExpansionAtMost(0), true)
    check("a non-number raises", not pcall(ClassicExpansionAtMost))
end })

-- IsHelpfulItem / IsHarmfulItem (item/Spell.cpp) and IsCurrentItem (item/Current.cpp).
test("IsHelpfulItem, IsHarmfulItem, IsCurrentItem", { function()
    local hs = 6948
    check_eq("the Hearthstone is not harmful", IsHarmfulItem(hs), nil)
    local helpful = IsHelpfulItem(hs)
    check("IsHelpfulItem answers 1 or nil", helpful == 1 or helpful == nil, helpful)
    check_eq("not casting it", IsCurrentItem(hs), nil)
    check_eq("an item with no use", IsHelpfulItem(0), nil)
end })

-- The C_Item template readers (item/*.cpp), on the Hearthstone the rig carries.
test("C_Item template readers", { function()
    local hs = 6948
    C_Item.RequestLoadItemDataByID(hs)
    need("the Hearthstone's template", GetItemInfo(hs) ~= nil)
    check_eq("GetItemMaxStackSizeByID", C_Item.GetItemMaxStackSizeByID(hs), 1)
    check_eq("GetItemSellPriceByID", C_Item.GetItemSellPriceByID("item:6948"), 0)
    local name, spell = C_Item.GetItemSpell(hs)
    check("GetItemSpell", name == "Hearthstone" and spell == 8690, { name, spell })
    check_eq("IsEquippableItem", C_Item.IsEquippableItem(hs), false)
    check_eq("IsConsumableItem", C_Item.IsConsumableItem(hs), false)
    check_eq("GetItemIDForItemInfo of a link", C_Item.GetItemIDForItemInfo("|Hitem:6948:0:0:0|h"), hs)
    check_eq("GetItemIDForItemInfo of a name", C_Item.GetItemIDForItemInfo("Hearthstone"), nil)
    check_eq("GetItemSetIDByID", C_Item.GetItemSetIDByID(hs), nil)
    check_eq("GetItemInventorySlotKey(1)", C_Item.GetItemInventorySlotKey(1), "INVTYPE_HEAD")
    check_eq("GetItemInventorySlotInfo(1)", C_Item.GetItemInventorySlotInfo(1), INVTYPE_HEAD)
    check_eq("GetItemInventorySlotKey(0)", C_Item.GetItemInventorySlotKey(0), nil)
    check("a non-location raises", not pcall(C_Item.GetItemMaxStackSize, 5))
    local link
    for s = 1, 19 do link = link or GetInventoryItemLink("player", s) end
    need("an equipped item", link ~= nil)
    local slot
    for s = 1, 19 do if not slot and GetInventoryItemLink("player", s) then slot = s end end
    local loc = ItemLocation:CreateFromEquipmentSlot(slot)
    check_eq("an equipped item is equippable", C_Item.IsEquippableItem(link), true)
    check_eq("GetItemMaxStackSize at its slot", C_Item.GetItemMaxStackSize(loc), 1)
    check("GetItemIcon at its slot", type(C_Item.GetItemIcon(loc)) == "string", C_Item.GetItemIcon(loc))
    check_eq("IsItemDataCached at its slot", C_Item.IsItemDataCached(loc), true)
end })

-- GetItemClassInfo / GetItemSubClassInfo (item/TypeInfo.cpp).
test("C_Item: class and subclass info", {
    function()
        check_eq("Weapon", GetItemClassInfo(2), "Weapon")
        check_eq("C_Item's twin", C_Item.GetItemClassInfo(4), "Armor")
        check_eq("an unknown class", GetItemClassInfo(99), nil)
        local name, inv = GetItemSubClassInfo(4, 1)
        check_eq("cloth", name, "Cloth")
        check_eq("cloth shows by slot", inv, true)
        name, inv = C_Item.GetItemSubClassInfo(2, 7)
        info("2/7", name, inv)
        check("a sword name", name and string.find(name, "Sword") ~= nil)
        check_eq("swords show by subclass", inv, false)
        check_eq("no row", GetItemSubClassInfo(2, 99), nil)
        check_eq("Enum.ItemClass", Enum.ItemClass.Weapon, 2)
        check_eq("Enum.InventoryType", Enum.InventoryType.IndexBagType, 18)
        check_eq("CLASSIC_API_VERSION", CLASSIC_API_VERSION, 12601)
    end,
})

-- C_Item.GetItemStats / GetItemStatDelta (item/Stats.cpp): Lionheart Helm carries stat slots,
-- armor and two on-equip spells (+2% crit, +2% hit).
test("C_Item: GetItemStats, GetItemStatDelta", {
    function() C_Item.RequestLoadItemDataByID(12640); C_Item.RequestLoadItemDataByID(25) end,
    until_(function() return C_Item.IsItemDataCachedByID(12640) and C_Item.IsItemDataCachedByID(25) end, 5, "the templates"),
    function()
        local s = C_Item.GetItemStats(12640)
        show(s)
        check("a table", type(s) == "table")
        if not s then return end
        check("strength", (s.ITEM_MOD_STRENGTH_SHORT or 0) > 0)
        check("armor", (s.RESISTANCE0_NAME or 0) > 0)
        check_eq("melee crit from the equip spell", s.ITEM_MOD_CRIT_MELEE_RATING, 2)
        check_eq("melee hit from the equip spell", s.ITEM_MOD_HIT_MELEE_RATING, 2)
        check_eq("no zero entries", s.ITEM_MOD_MANA_SHORT, nil)
        local link = select(2, GetItemInfo(12640))
        local t = { keep = 1 }
        check("a link and a passed table", C_Item.GetItemStats(link, t) == t and t.keep == 1 and t.RESISTANCE0_NAME == s.RESISTANCE0_NAME)
        local w = C_Item.GetItemStats(25)
        check("a weapon's DPS", w and (w.ITEM_MOD_DAMAGE_PER_SECOND_SHORT or 0) > 0)
        local d = C_Item.GetItemStatDelta(12640, 12640)
        check("no delta with itself", d and next(d) == nil)
        d = C_Item.GetItemStatDelta(25, 12640)
        check("the delta's sign", d and d.ITEM_MOD_STRENGTH_SHORT == -s.ITEM_MOD_STRENGTH_SHORT)
        check_eq("uncached", C_Item.GetItemStats(19999), nil)
        check("a bad item raises", not pcall(C_Item.GetItemStats, {}))
    end,
})

-- pfUI's totems and SuperCleveRoidMacros index tables by these: neither may be nil in game.
test("Spellbook entries carry their spell id", { function()
    local i, missing, n = 1, nil, 0
    local info = C_SpellBook.GetSpellBookItemInfo(i, Enum.SpellBookSpellBank.Player)
    while info do
        n = n + 1
        if not info.spellID and not missing then missing = info.name .. " (" .. tostring(info.subName) .. ")" end
        i = i + 1
        info = C_SpellBook.GetSpellBookItemInfo(i, Enum.SpellBookSpellBank.Player)
    end
    need("a spellbook", n > 0)
    check_eq("every entry has a spellID", missing, nil)
    check_eq("Prowl's name by id", C_Spell.GetSpellName(5215), "Prowl")
    check_eq("Shadowmeld's name by id", C_Spell.GetSpellName(20580), "Shadowmeld")
end })

-- pfUI's heal prediction names its own cast's target from UNIT_SPELLCAST_SENT (arg2 the target
-- token, arg3 the castGUID the cast's later events carry); with no SENT, a heal on another unit
-- was drawn on the player's own bar.
test("UNIT_SPELLCAST_SENT names the target and the castGUID", {
    refresh(), target_mob(),
    function(c) listen("UNIT_SPELLCAST_SENT", "UNIT_SPELLCAST_START", "UNIT_SPELLCAST_SUCCEEDED") end,
    mark(),
    function(c) CastSpellByName("Frostbolt(Rank 1)") end,
    expect("sent", "UNIT_SPELLCAST_SENT", function(a) return a[1] == "player" and a[4] == FB1 end),
    expect("start", "UNIT_SPELLCAST_START", function(a) return a[1] == "player" and a[3] == FB1 end),
    function(c)
        check_eq("the target's token", c.sent and c.sent.args[2], "target")
        check("the castGUID START carries", c.sent and c.start and c.sent.args[3] == c.start.args[2],
            { c.sent and c.sent.args[3], c.start and c.start.args[2] })
        return 2
    end,
    refresh(), mark("t2"),
    function(c) ClearTarget(); CastSpellByName("Frost Nova") end,
    expect("sent2", "UNIT_SPELLCAST_SENT", function(a) return a[1] == "player" end, 3, "t2"),
    expect("done2", "UNIT_SPELLCAST_SUCCEEDED", function(a) return a[1] == "player" end, 3, "t2"),
    function(c)
        check("an instant's SENT and SUCCEEDED share a castGUID",
            c.sent2 and c.done2 and c.sent2.args[3] == c.done2.args[2] and c.sent2.args[3] ~= "",
            { c.sent2 and c.sent2.args[3], c.done2 and c.done2.args[2] })
    end,
})

-- Encounters (combatlog/Encounter.cpp, unit/Boss.cpp): a creature an addon lists is a boss; the
-- first fight with it is an encounter, it is boss1 until the end, and each change fires
-- INSTANCE_ENCOUNTER_ENGAGE_UNIT. pfUI's boss frames read boss1-boss5 off that event.
test("a listed creature the group fights is boss1 until it dies", {
    function(c)
        check_eq("no listed bosses to start", table.getn(C_InstanceEncounter.GetBossCreatureIDs()), 0)
        C_InstanceEncounter.AddBossCreatureID({ MOB.entry, 99999 })
        C_InstanceEncounter.RemoveBossCreatureID(99999)
        check_eq("the list", C_InstanceEncounter.GetBossCreatureIDs()[1], MOB.entry)
        local ok, err = pcall(C_InstanceEncounter.AddBossCreatureID, { 1, "x" })
        check("a bad field raises and names it", not ok and string.find(err or "", "Current Field: %[2%]") ~= nil, err)
        check_eq("nothing from the bad call was added", table.getn(C_InstanceEncounter.GetBossCreatureIDs()), 1)
        check_eq("no boss1 outside an encounter", UnitExists("boss1"), nil)
    end,
    refresh(), target_mob(), hold_mob(true),
    function(c) listen("INSTANCE_ENCOUNTER_ENGAGE_UNIT") end,
    mark(),
    function(c) CastSpellByName("Frostbolt(Rank 1)") end,
    expect("engage", "INSTANCE_ENCOUNTER_ENGAGE_UNIT", nil, 6),
    function(c)
        local _, g = UnitExists("boss1")
        check_eq("boss1 is the wolf", g, c.mob)
        check_eq("boss2 is nobody", UnitExists("boss2"), nil)
        check_eq("boss1 is the target", UnitIsUnit("boss1", "target"), 1)
        c.dead = GetTime()
        gm(".die")
    end,
    expect("ended", "INSTANCE_ENCOUNTER_ENGAGE_UNIT", nil, 6, "dead"),
    function(c)
        check_eq("no boss1 after the kill", UnitExists("boss1"), nil)
        C_InstanceEncounter.RemoveBossCreatureID(MOB.entry)
        check_eq("the list is empty again", table.getn(C_InstanceEncounter.GetBossCreatureIDs()), 0)
    end,
})

test("the combat log keeps entries for combatLogRetentionTime seconds", {
    function(c)
        check_eq("the default", CombatLogGetRetentionTime(), 300)
        CombatLogSetRetentionTime(120)
        check_eq("set", GetCVar("combatLogRetentionTime"), "120")
        local ok, err = pcall(CombatLogSetRetentionTime, "abc")
        check("a non-number raises", not ok and string.find(err or "", "Usage: CombatLogSetRetentionTime") ~= nil, err)
        CombatLogSetRetentionTime(300)
    end,
})

test("the tracking list is the book's tracking spells", {
    gm_at("player", ".learn 2383"),
    gm_at("player", ".learn 2580"),
    wait(1),
    function()
        -- The walk the list stands for: the book's spells with a tracking aura, in book order.
        local want, i = {}, 1
        while GetSpellName(i, "spell") do
            local id = select(10, GetSpellInfo(i, "spell"))
            local a = { select(8, __nampower_spell(id)) }
            for k = 1, 3 do
                if a[k] == 44 or a[k] == 45 or a[k] == 151 then
                    table.insert(want, { id = id, name = GetSpellName(i, "spell"), texture = GetSpellTexture(i, "spell") })
                    break
                end
            end
            i = i + 1
        end
        need("Find Herbs and Find Minerals are known", table.getn(want) >= 2, table.getn(want))
        check_eq("GetNumTrackingTypes", GetNumTrackingTypes(), table.getn(want))
        for n = 1, table.getn(want) do
            local name, texture, active, category, id = GetTrackingInfo(n)
            check_eq("name " .. n, name, want[n].name)
            check_eq("texture " .. n, string.lower(texture or ""), string.lower(want[n].texture or ""))
            check_eq("not active " .. n, active, nil)
            check_eq("category " .. n, category, "spell")
            check_eq("spellID " .. n, id, want[n].id)
        end
        check_eq("past the list", count(GetTrackingInfo(table.getn(want) + 1)), 0)
        check_eq("index 0", count(GetTrackingInfo(0)), 0)
        check("no number raises", not pcall(GetTrackingInfo, "x"))
        SetTracking(1)
    end,
    wait(3),
    function()
        local _, texture, active, _, id = GetTrackingInfo(1)
        check_eq("SetTracking(1) turned it on", active, 1)
        check("the active icon is a path", type(texture) == "string", texture)
        SetTracking()
    end,
    wait(2),
    function()
        check_eq("SetTracking() turned it off", select(3, GetTrackingInfo(1)), nil)
        check_eq("GetTrackingTexture", GetTrackingTexture(), nil)
    end,
    gm_at("player", ".unlearn 2383"),
    gm_at("player", ".unlearn 2580"),
})
