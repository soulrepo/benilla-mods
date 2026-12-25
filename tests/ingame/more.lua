-- The ClassicAPI functions no installed addon calls: colours, dates, coins, hex, CVars, spell
-- facts, the spell book's tabs, the quest log, units, creature tables.

listen("CHAT_MSG_SYSTEM")

local function raises(label, usage, f, a)
    local ok, err = pcall(f, a)
    check(label, not ok and string.find(tostring(err), usage, 1, true), err)
end

test("C_DateAndTime: the calendar", {
    function()
        local D = C_DateAndTime
        local d = { year = 2024, month = 2, monthDay = 28, weekday = 4, hour = 23, minute = 30 }
        local n = D.AdjustTimeByDays(d, 2)
        check_eq("leap day passed", n.month .. "/" .. n.monthDay, "3/1")
        n = D.AdjustTimeByMinutes(d, 45)
        check_eq("over midnight", n.monthDay .. " " .. n.hour .. ":" .. n.minute, "29 0:15")
        check_eq("earlier first", D.CompareCalendarTime(d, n), 1)
        check_eq("same", D.CompareCalendarTime(d, d), 0)
        local now = D.GetCurrentCalendarTime()
        local h, m = GetGameTime()
        check("the realm clock", now.hour == h and math.abs(now.minute - m) <= 1, now, h, m)
        local s = D.GetSecondsUntilDailyReset()
        check("reset within a day", s and s >= 0 and s <= 86400, s)
    end,
})

test("colours, coins, hex, edit distance", {
    function()
        check_eq("hex", C_EncodingUtil.EncodeHex("Az"), "417a")
        check_eq("back", C_EncodingUtil.DecodeHex("417a"), "Az")
        check_eq("distance", CalculateStringEditDistance("kitten", "sitting"), 3)
        info("coins", GetCoinText(12345, ", "))
        check("coins", string.find(GetCoinText(12345, ", "), "45"), GetCoinText(12345, ", "))
        check_eq("wrapped", C_ColorUtil.WrapTextInColorCode("a", "ff112233"), "|cff112233a|r")
    end,
})

test("C_CVar.GetCVarInfo", {
    function()
        local v, d, account = C_CVar.GetCVarInfo("MasterVolume")
        check("a value and a default", type(v) == "string" and type(d) == "string", v, d)
        check_eq("account", account, false)
        check_eq("none", C_CVar.GetCVarInfo("noSuchCVar"), nil)
        check_eq("exists", C_CVar.DoesCVarExist("MasterVolume"), true)
        check_eq("does not", C_CVar.DoesCVarExist("noSuchCVar"), false)
        check_eq("loaded", C_CVar.AreCVarsLoaded(), true)
        raises("usage", "Usage: C_CVar.GetCVarInfo", C_CVar.GetCVarInfo)
    end,
})

test("SendSystemMessage", {
    mark(),
    function() SendSystemMessage("octo system line") end,
    expect("said", "CHAT_MSG_SYSTEM", function(e) return e[1] == "octo system line" end, 3),
})

test("spell facts and the spell book", {
    function()
        check_eq("self buff", C_Spell.IsSelfBuff(168), true)        -- Frost Armor
        check_eq("not one", C_Spell.IsSelfBuff(133), false)
        check_eq("wand", C_Spell.IsRangedAutoAttackSpell(5019), true)
        check_eq("no reagent", C_Spell.GetSpellCastCount(133), 0)
        local tabs = C_SpellBook.GetNumSpellBookSkillLines()
        check_eq("tabs", tabs, GetNumSpellTabs())
        for i = 1, tabs do
            local t = C_SpellBook.GetSpellBookSkillLineInfo(i)
            local name, _, offset, count = GetSpellTabInfo(i)
            check_eq("name " .. i, t.name, name)
            if count > 0 then
                check_eq("line of its first", C_SpellBook.GetSpellBookItemSkillLineIndex(offset + 1), i)
            end
        end
        check_eq("no such tab", C_SpellBook.GetSpellBookSkillLineInfo(tabs + 1), nil)
    end,
})

test("the quest log rows", {
    function()
        check_eq("past the end", C_QuestLog.GetInfo(GetNumQuestLogEntries() + 1), nil)
        check_eq("not held", C_QuestLog.GetLogIndexForQuestID(1), nil)
        raises("usage", "Usage: GetLogIndexForQuestID(questID)", C_QuestLog.GetLogIndexForQuestID)
        for i = 1, GetNumQuestLogEntries() do
            local q = C_QuestLog.GetInfo(i)
            if not q.isHeader then check_eq("found " .. i, C_QuestLog.GetLogIndexForQuestID(q.questID), i) end
        end
    end,
})

test("creature tables", {
    function()
        check_eq("wolf", C_CreatureInfo.GetCreatureFamilyInfo(1).name, "Wolf")
        check_eq("beast", C_CreatureInfo.GetCreatureTypeInfo(1).name, "Beast")
        check("ids", table.getn(C_CreatureInfo.GetCreatureTypeIDs()) >= 10)
        check("families", table.getn(C_CreatureInfo.GetCreatureFamilyIDs()) >= 20)
        check_eq("none", C_CreatureInfo.GetCreatureFamilyInfo(9999), nil)
    end,
})

test("units", {
    target_mob(),
    function()
        local f = UnitFacing("player")
        check("facing", f and f >= 0 and f < 6.2832, f)
        check_eq("not a pet", UnitIsPet("target"), false)
        check_eq("not a minion", UnitIsMinion("target"), false)
        check_eq("no owner", UnitOwnerGUID("target"), nil)
        check_eq("targetable", IsUnitUntargetable("target"), false)
        info("family", UnitCreatureFamilyID("target"))
        raises("usage", 'Usage: UnitFacing("unit")', UnitFacing)
        local _, guid = UnitExists("target")
        local entry = guid and tonumber(string.sub(guid, 7, 12), 16)
        if entry then
            local x, y, d = ClosestUnitPosition(entry)
            check("the nearest of its kind", x and y and d < 100, entry, x, y, d)
            local c = C_CreatureInfo.GetCreatureInfoByID(entry)
            check_eq("its record", c and c.name, UnitName("target"))
        end
        check_eq("none held", ClosestUnitPosition(16777214), nil)
    end,
})

test("talents and skill lines", {
    function()
        local id = GetTalentIDByIndex(1, 1)
        check("own talent", type(id) == "number" and id > 0, id)
        check_eq("named class", GetTalentIDByIndex(1, 1, 8), id)
        local s1, s2 = GetTalentSpellID(1, 1, 1), GetTalentSpellID(1, 1, 2)
        check("rank spells", s1 and s2 and s1 ~= s2, s1, s2)
        check_eq("its name", (GetSpellInfo(s1)), (GetTalentInfo(1, 1)))
        check_eq("another class", (GetSpellInfo(GetTalentSpellID(1, 1, 1, 1))) ~= nil, true)
        check_eq("no tab", GetTalentSpellID(9, 1), nil)
        local name, line = C_SpellBook.GetSpellSkillLine(133)
        check_eq("Fireball's line", name, "Fire")
        check_eq("line name", C_SpellBook.GetSkillLineName(line), "Fire")
        local rank, max = C_SpellBook.GetSkillLineRank(136)   -- Staves
        info("staves", rank, max)
        check_eq("no line", C_SpellBook.GetSkillLineName(99999), nil)
        check_eq("resets", C_Spell.ResetsMeleeSwing(133), true)
    end,
})

test("power types, marks, groups, PvP, login", {
    target_mob(),
    function()
        check_eq("mana", UnitHasPowerType("player", 0), true)
        check_eq("no combo", UnitHasPowerType("player", 4), false)
        check_eq("rage shown", UnitPowerDisplayMod(1), 10)
        check_eq("partial", UnitPartialPower("player"), 0)
        check_eq("not possessed", UnitIsPossessed("target"), false)
        check_eq("nothing to loot", UnitHasLootInteraction("target"), false)
        check_eq("none near", type(C_Loot.GetNearbyLootableUnits()), "table")
        check_eq("alone", UnitInAnyGroup(), false)
        check_eq("in world", IsPlayerInWorld(), true)
        check_eq("staying", IsLoggingOut(), false)
        check_eq("no timer", IsPVPTimerRunning(), false)
        check_eq("at rest", GetPVPTimer(), 301000)
        info("desired", GetPVPDesired())
        check_eq("alive", table.getn(C_DeathInfo.GetSelfResurrectOptions()), 0)
        SetRaidTarget("target", 1)
    end,
    until_(function() return GetNextAvailableRaidTargetMarkerIndex(1) == 2 end, 3, "the star is taken"),
    function()
        check_eq("wraps", GetNextAvailableRaidTargetMarkerIndex(8, false, true), 8)
        check_eq("down", GetNextAvailableRaidTargetMarkerIndex(1, true), 0)
        SetRaidTarget("target", 0)
    end,
})

test("friends, languages, macros, action slots", {
    function()
        check_eq("no friend", C_FriendList.IsFriend("Nosuchname"), false)
        check_eq("not ignored", C_FriendList.IsIgnored("Nosuchname"), false)
        check_eq("asked", C_FriendList.SendWhoQueryByName("Nosuchname"), true)
        check_eq("too soon", C_FriendList.SendWhoQueryByName("Nosuchname"), false)
        check_eq("empty slot", C_ActionBar.HasAction(120), HasAction(120) ~= nil)
        check_eq("no slot", C_ActionBar.HasAction(999), nil)
        check_eq("no merchant", C_MerchantFrame.GetItemInfo(1), nil)
        check_eq("no macro", GetMacroItem(1), nil)
        check_eq("no pet", C_StableInfo.GetStablePetInfo(1), nil)
    end,
    until_(function() return not C_FriendList.IsWhoQueryPending() end, 5, "the who answer"),
})

test("item details", {
    function() gm(".additem 159 2") return 0.5 end,
    until_(function() return C_Item.GetItemCount(159) >= 2 end, 5, "the water"),
    function(c)
        for bag = 0, 4 do
            for slot = 1, GetContainerNumSlots(bag) or 0 do
                local link = GetContainerItemLink(bag, slot)
                if link and string.find(link, "item:159:") then c.loc = ItemLocation:CreateFromBagAndSlot(bag, slot) end
            end
        end
        need("water in a bag", c.loc ~= nil)
        check_eq("not bound", C_Item.IsBound(c.loc), false)
        local open, can = C_Item.IsItemOpenable(c.loc)
        check("not openable", open == false and can == false, open, can)
        local has, ms, charges, id = C_Item.GetItemTempEnchantInfo(c.loc)
        check("no enchant", has == false and ms == 0 and charges == 0 and id == 0, has, ms, charges, id)
        check_eq("usable", (C_Item.IsUsableItem(159)), true)
        check_eq("the global", (IsUsableItem(159)), 1)
        check_eq("not carried", (C_Item.IsUsableItem(19019)), false)
        check_eq("no cursor item", C_Cursor.GetCursorItem(), nil)
        PickupContainerItem(c.loc:GetBagAndSlot())
        local held = C_Cursor.GetCursorItem()
        need("held", held ~= nil)
        check_eq("where it came from", held.slotIndex, c.loc.slotIndex)
        ClearCursor()
        check_eq("no buyback", GetBuybackItemLink(1), nil)
        check_eq("no buyback id", C_MerchantFrame.GetBuybackItemID(1), nil)
        check_eq("no recipe", GetTradeSkillRecipeLink(1), nil)
        check_eq("no craft", GetCraftSpellID(1), nil)
        check_eq("no service", GetTrainerServiceItemLink(1), nil)
        check_eq("no arena", (IsActiveBattlefieldArena()), false)
        check_eq("empty action", C_ActionBar.GetItemActionOnEquipSpellID(120), nil)
        check_eq("nobody talks", table.getn(C_GossipInfo.GetOptions()) + C_GossipInfo.GetNumAvailableQuests(), 0)
    end,
})

test("InteractUnit opens a gossip window C_GossipInfo reads", {
    function() gm(".npc summon 6740") return 0.5 end,   -- Innkeeper Allison
    wait(1.0),
    function() TargetByName("Innkeeper Allison", true) end,
    wait(0.3),
    function() need("the innkeeper", UnitExists("target") ~= nil) check_eq("clicked", InteractUnit("target"), 1) end,
    until_(function() return C_GossipInfo.GetNumOptions() > 0 or (MerchantFrame and MerchantFrame:IsVisible()) end, 5, "a window"),
    function()
        local options = C_GossipInfo.GetOptions()
        check("options", table.getn(options) > 0, table.getn(options))
        if options[1] then
            check("a name", type(options[1].name) == "string" and options[1].name ~= "", options[1].name)
            info("option", options[1].gossipOptionID, options[1].icon, options[1].name)
        end
        check("text", string.len(C_GossipInfo.GetText() or "") > 0, C_GossipInfo.GetText())
        check_eq("as the client counts", table.getn(C_GossipInfo.GetAvailableQuests()), C_GossipInfo.GetNumAvailableQuests())
        for i, o in ipairs(options) do
            if string.find(string.lower(o.name), "browse") then C_GossipInfo.SelectOption(o.gossipOptionID) return end
        end
        info("no goods option")
    end,
    until_(function() return GetMerchantNumItems() > 0 end, 5, "her goods"),
    function()
        local item = C_MerchantFrame.GetItemInfo(1)
        need("a row", item ~= nil)
        check("priced", item.itemID > 0 and item.price > 0 and item.stackCount > 0, item.itemID, item.price)
        check_eq("empty buyback", GetBuybackItemLink(12), nil)
        CloseMerchant()
    end,
})

test("the new events", {
    function() listen("PVP_TIMER_UPDATE", "SELF_RES_SPELL_CHANGED", "LEARNED_SPELL_IN_SKILL_LINE", "COMBO_TARGET_CHANGED") end,
    gm_at("player", ".unlearn 5504"),
    wait(1),
    mark(),
    gm_at("player", ".learn 5504"),   -- Conjure Water, rank 1
    expect("learned", "LEARNED_SPELL_IN_SKILL_LINE", nil, 5),
    function(c)
        need("it came", c.learned ~= nil)
        check_eq("the spell", c.learned.args[1], 5504)
        check("its tab", c.learned.args[2] >= 1, c.learned.args[2])
    end,
    -- The unlearn took the later ranks too.
    gm_at("player", ".learn 5505", ".learn 5506", ".learn 6127", ".learn 10138", ".learn 10139", ".learn 10140"),
    function(c) SetPVP(true) end,
    until_(GetPVPDesired, 5, "PvP asked for"),
    function() SetPVP(true) end,
    wait(1),
    function() check_eq("asking twice changes nothing", GetPVPDesired(), true) SetPVP(false) end,
    until_(function() return not GetPVPDesired() end, 5, "PvP given up"),
    function()
        info("timer", IsPVPTimerRunning(), GetPVPTimer(), UnitIsPVP("player"))
        if UnitIsPVP("player") then
            check_eq("the timer runs", IsPVPTimerRunning(), true)
            check("under five minutes and a second", GetPVPTimer() <= 301000 and GetPVPTimer() > 290000, GetPVPTimer())
        end
    end,
})
