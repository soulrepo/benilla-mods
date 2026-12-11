-- What ClassicAPI 1.24.5 added over 1.23.9: the natives the bundled Lua now expects, the system
-- probes, the quest leaderboard rules, the charges reader and the hook rules. The target-trigger
-- aura attribution (Improved Scorch) has no test: the test server never procs Fire Vulnerability.

local HEARTHSTONE = 6948

test("ProxyUtil, mapvalues, hooksecurefunc's forbidden set, HookScript", { function()
    local private = { n = 0 }
    function private:Add(a, b) self.n = self.n + a + b; return self.n, "x" end
    local pc = { ToPrivate = function(self, proxy) return private end }
    local mixin = ProxyUtil.CreateProxyMixin(pc, private, { "Add" })
    local n, x = mixin.Add({}, 2, 3)
    check_eq("the proxy calls the private method", n, 5)
    check_eq("with every return", x, "x")
    check("a non-table funcs raises", not pcall(ProxyUtil.CreateProxyMixin, pc, private, nil))

    local a, b, c = mapvalues(function(v) return v * 2 end, 1, 2, 3)
    check("mapvalues", a == 2 and b == 4 and c == 6, { a, b, c })
    check("mapvalues wants a function", not pcall(mapvalues, 1, 2))

    local ok, err = pcall(hooksecurefunc, "tostring", function() end)
    check("a library function is refused", not ok and string.find(err or "", "forbidden"), err)
    local ok2 = pcall(hooksecurefunc, "mapvalues", function() end)
    check("mapvalues is refused", not ok2)
    OCTO_HOOKME = function() return 1 end
    local ran = 0
    hooksecurefunc("OCTO_HOOKME", function() ran = ran + 1 end)
    check_eq("an addon's function hooks", OCTO_HOOKME(), 1)
    check_eq("and runs the hook", ran, 1)
    OCTO_NOHOOK = function() end
    setsecurehookforbidden(OCTO_NOHOOK)
    check("setsecurehookforbidden refuses it", not pcall(hooksecurefunc, "OCTO_NOHOOK", function() end))
    local ok3, err3 = pcall(hooksecurefunc, "OCTO_MISSING", function() end)
    check("a missing function", not ok3 and string.find(err3 or "", "is not a function"), err3)

    local f = CreateFrame("Frame")
    check_eq("HookScript with nothing set", f:HookScript("OnShow", function() end), true)
    check_eq("HookScript over a handler", f:HookScript("OnShow", function() end), true)
end })

test("System probes: minimap radius, fonts, monitors, profiler, battleground", { function()
    local r = C_Minimap.GetViewRadius()
    info("view radius", r)
    check("a view radius", type(r) == "number" and r > 0)
    local fonts = GetFonts()
    local has = false
    for _, n in ipairs(fonts or {}) do if n == "GameFontNormal" then has = true end end
    check("GetFonts lists GameFontNormal", has, fonts and table.getn(fonts))
    local fi = GetFontInfo("GameFontNormal")
    info("GameFontNormal", fi and fi.height, fi and fi.outline, fi and fi.shadow and fi.shadow.x)
    check("GetFontInfo by name", fi and fi.height > 0 and fi.color and fi.color.r)
    check_eq("an unknown font", GetFontInfo("NoSuchFontAnywhere"), nil)
    local fo = GetFontInfo(GameFontNormal)
    check("GetFontInfo by object", fo and fo.height == fi.height)
    check("GetFontInfo wants a font", not pcall(GetFontInfo, 3))
    local n = GetMonitorCount()
    info("monitors", n, GetMonitorName(1), GetMonitorName(2), GetMonitorAspectRatio(1))
    check("a monitor count", n >= 1)
    check("an aspect ratio", GetMonitorAspectRatio(1) > 0)
    check_eq("C_AddOnProfiler.GetTopKAddOnsForMetric", type(C_AddOnProfiler.GetTopKAddOnsForMetric(0, 5)), "table")
    check_eq("UnitInBattleground out of one", UnitInBattleground("player"), nil)
end })

test("C_PlayerInfo: cached and loaded player data", {
    function(c)
        local me = UnitGUID("player")
        check_eq("my data is cached", C_PlayerInfo.IsPlayerDataCachedByGUID(me), true)
        check_eq("a bad guid", C_PlayerInfo.IsPlayerDataCachedByGUID("nope"), false)
        check_eq("a creature guid loads nothing", C_PlayerInfo.RequestLoadPlayerDataByGUID("0xF130000000000001"), false)
        c.got = {}
        c.f = CreateFrame("Frame")
        c.f:RegisterEvent("PLAYER_DATA_LOAD_RESULT")
        c.f:SetScript("OnEvent", function(self, event, guid, ok) table.insert(c.got, { guid, ok }) end)
        check_eq("a request", C_PlayerInfo.RequestLoadPlayerDataByGUID(me), true)
    end,
    until_(function(c) return table.getn(c.got) > 0 end, 5, "PLAYER_DATA_LOAD_RESULT"),
    function(c)
        check("my guid, loaded", c.got[1][1] == UnitGUID("player") and c.got[1][2] == true, c.got[1])
        c.f:UnregisterAllEvents()
    end,
})

test("C_Container.GetContainerItemCharges", { function()
    for b = 0, 4 do
        for s = 1, GetContainerNumSlots(b) do
            if C_Container.GetContainerItemID(b, s) == HEARTHSTONE then
                check_eq("the hearthstone's uses", C_Container.GetContainerItemCharges(b, s), 1)
            end
            if not GetContainerItemLink(b, s) then
                check_eq("an empty slot", C_Container.GetContainerItemCharges(b, s), nil)
            end
        end
    end
    check("a usage error", not pcall(C_Container.GetContainerItemCharges))
end })

-- Quest 4146 "Zapper Fuel" requires its own source item 11319, which is no leaderboard
-- (quest/LeaderBoard.cpp).
test("GetQuestLogLeaderBoardID skips the source item", {
    function() gm(".quest add 4146") end,
    until_(function(c)
        for i = 1, GetNumQuestLogEntries() do
            if C_QuestLog.GetQuestIDForLogIndex(i) == 4146 then c.row = i; return true end
        end
    end, 5, "the quest in the log"),
    function(c) C_QuestLog.RequestLoadQuestByID(4146) end,
    until_(function() return C_QuestLog.IsQuestDataCachedByID(4146) end, 5, "the quest cached"),
    function(c)
        local id, kind = GetQuestLogLeaderBoardID(1, c.row)
        info("leaderboard 1", id, kind, GetQuestLogLeaderBoard(1, c.row))
        check_eq("objective 1 is the fuel", id, 11318)
        check_eq("an item", kind, "item")
        check_eq("objectives counted as the log counts them", C_QuestLog.GetNumQuestObjectives(4146),
            GetNumQuestLeaderBoards(c.row))
        SelectQuestLogEntry(c.row)
        check_eq("the selected quest", GetQuestLogLeaderBoardID(1), 11318)
        check_eq("past the last", GetQuestLogLeaderBoardID(9, c.row), nil)
        check("a usage error", not pcall(GetQuestLogLeaderBoardID))
        check_eq("no giver, no dialog", C_QuestLog.GetQuestDialogInfo(), nil)
        gm(".quest remove 4146")
    end,
})

-- Button:Set*Atlas (frame/StateAtlas.cpp): the atlas required, an unknown one a no-op.
test("Button state atlases", { function()
    local name = __CAPI_ATLASES and __CAPI_ATLASES[1] and __CAPI_ATLASES[1][1]
    need("an atlas to set", name)
    local b = CreateFrame("Button")
    b:SetNormalAtlas("NoSuchAtlasHere")
    check_eq("an unknown atlas makes no texture", b:GetNormalTexture(), nil)
    b:SetNormalAtlas(name)
    local t = b:GetNormalTexture()
    check_eq("the normal texture holds the atlas", t and t:GetAtlas(), name)
    b:SetHighlightAtlas(name, "BLEND")
    local h = b:GetHighlightTexture()
    check_eq("the highlight texture holds it", h and h:GetAtlas(), name)
    check("the atlas is required", not pcall(b.SetPushedAtlas, b))
end })

-- baselib/StringLib.cpp, Scrub.cpp, DiffTime.cpp, MathLib.cpp; table/Maxn, Create, RemoveMulti.
test("String and table helpers", { function()
    local a, b, c = (" "):split("x y z")
    check_eq("(sep):split(str) splits str", (a or "") .. (b or "") .. (c or ""), "xyz")
    check("string.split is strsplit", string.split == strsplit)
    local t = strsplittable(",", "a,b,,c")
    check_eq("strsplittable keeps empty pieces", table.getn(t), 4)
    check_eq("strsplittable caps pieces", strsplittable(",", "a,b,c", 2)[2], "b,c")
    check_eq("strrev", strrev("abc"), "cba")
    check_eq("string.concat", string.concat("a", 1, "b"), "a1b")
    check_eq("strmatch", strmatch("key=val", "=(%a+)"), "val")
    local n = 0
    for w in gmatch("a b c", "%a") do n = n + 1 end
    check_eq("gmatch iterates", n, 3)
    local r, cnt = strreplace("a.b.c", ".", "-")
    check_eq("strreplace is plain", r, "a-b-c")
    check_eq("strreplace counts", cnt, 2)
    check_eq("strreplace empty find", select(2, strreplace("abc", "", "x")), 0)
    check_eq("strlenutf8 counts code points", strlenutf8("h\195\169llo"), 5)
    check("strcmputf8i folds ASCII", strcmputf8i("Apple", "aPPLE") == 0)
    check("strcmputf8i folds Latin-1", strcmputf8i("\195\169", "\195\137") == 0)
    check("strcmputf8i orders", strcmputf8i("abc", "abd") < 0)
    local x, y, z = scrub(1, {}, "s")
    check("scrub drops tables", x == 1 and y == nil and z == "s")
    check_eq("difftime", difftime(10, 4), 6)
    check_eq("table.maxn sees past holes", table.maxn({ 1, nil, 3, [10] = 1 }), 10)
    check_eq("table.create makes a table", type(table.create(4, 2)), "table")
    local arr = { "a", "b", "c", "d" }
    local p, q = table.removemulti(arr, 2, 2)
    check("removemulti returns the removed", p == "b" and q == "c")
    check_eq("removemulti shifts down", table.getn(arr) .. arr[1] .. arr[2], "2ad")
    check("math.cosh(0) is 1", math.cosh(0) == 1)
    check("forbidden to hook", not pcall(hooksecurefunc, "strlenutf8", function() end))
end })

-- item/scrape, item/EnchantInfo.cpp, spell/EffectMechanic.cpp, combat/Attack.cpp, item/UseAtCursor.cpp.
test("Item ids, enchant info, effect mechanics, attack verbs", { function()
    check_eq("GetMerchantItemID with no merchant", GetMerchantItemID(1), nil)
    check_eq("GetLootSlotItemID with no loot", GetLootSlotItemID(1), nil)
    check("GetQuestLogItemID usage", not pcall(GetQuestLogItemID, "bogus", 1))
    check("GetMerchantItemID usage", not pcall(GetMerchantItemID))
    check_eq("GetAuctionSellItemID with no auction", GetAuctionSellItemID(), nil)
    local e = C_Item.GetEnchantInfo(1900)
    check_eq("Crusader's name", e and e.name, "Crusader")
    check_eq("Crusader's proc spell", e and e.spellID, 20007)
    check_eq("Crusader's first effect is a proc", e and e.effects[1] and e.effects[1].type, 1)
    check_eq("an unknown enchant", C_Item.GetEnchantInfo(999999), nil)
    check_eq("a bad enchant id", C_Item.GetEnchantInfo("x"), nil)
    local m = C_Spell.GetSpellEffectMechanics(122)
    -- This client's Spell.dbc keeps Frost Nova's root off its effects: three zeros, as upstream reads.
    check("three slots, each a number", m and type(m[1]) == "number" and type(m[3]) == "number")
    check_eq("Frostbolt's snare on effect 1", C_Spell.GetSpellEffectMechanics(116)[1], 11)
    check_eq("an unknown spell", C_Spell.GetSpellEffectMechanics(999999), nil)
    check("StopAttack idle is quiet", pcall(StopAttack))
    check_eq("StartAttack is a function", type(StartAttack), "function")
    check_eq("UseAtCursor with nothing to use", C_Item.UseAtCursor(999999), false)
end })

-- talent/Preview.cpp: the plan on the client.
test("Talent preview", { function()
    need("talent tabs", (GetNumTalentTabs() or 0) > 0)
    local info = C_SpecializationInfo.GetTalentInfo({ specializationIndex = 1, talentIndex = 1 })
    check("GetTalentInfo by index", info and info.talentID and info.tier == 1)
    local byPos = C_SpecializationInfo.GetTalentInfo({ specializationIndex = 1, tier = info.tier, column = info.column })
    check_eq("GetTalentInfo by tier and column", byPos and byPos.talentID, info.talentID)
    check_eq("previewRank starts at rank", info.previewRank, info.rank)
    check_eq("pets have none", C_SpecializationInfo.GetTalentInfo({ specializationIndex = 1, talentIndex = 1, isPet = true }), nil)
    local fired = 0
    local f = CreateFrame("Frame")
    f:RegisterEvent("PREVIEW_TALENT_POINTS_CHANGED")
    f:SetScript("OnEvent", function() fired = fired + 1 end)
    local free = UnitCharacterPoints("player") or 0
    AddPreviewTalentPoints(1, 1, 1)
    if free > 0 and info.rank < info.maxRank then
        check_eq("one point planned", GetPreviewTalentPointsSpent(1), 1)
        check_eq("the group total", GetGroupPreviewTalentPointsSpent(), 1)
        check_eq("the event fired", fired, 1)
        check_eq("previewRank moved", C_SpecializationInfo.GetTalentInfo({ specializationIndex = 1, talentIndex = 1 }).previewRank, info.rank + 1)
        AddPreviewTalentPoints(1, 1, -1)
        check_eq("taken back", GetPreviewTalentPointsSpent(1), 0)
    else
        check_eq("no free points, nothing planned", GetPreviewTalentPointsSpent(1), 0)
        check_eq("no change, no event", fired, 0)
    end
    -- A tier-3 talent with nothing below it is refused.
    for i = 1, GetNumTalents(1) do
        local _, _, tier, _, rank = GetTalentInfo(1, i)
        local _, _, spent = GetTalentTabInfo(1)
        if tier == 3 and spent < 10 then
            AddPreviewTalentPoints(1, i, 1)
            check_eq("a locked tier refuses", GetPreviewTalentPointsSpent(1), 0)
            break
        end
    end
    ResetGroupPreviewTalentPoints()
    check_eq("reset", GetGroupPreviewTalentPointsSpent(), 0)
    check("usage error", not pcall(AddPreviewTalentPoints, 1))
    f:UnregisterAllEvents()
end })

-- combatlog/DeathRecap.cpp, driven through the log's raw entries.
test("Death recap", { function()
    local me = UnitGUID("player")
    local foe = "0xF130000000001234"
    local raw = function(...) __classicapi_fire("CLASSICAPI_COMBAT_LOG_RAW", unpack(arg)) end
    local hp = UnitHealth("player")
    raw("SWING_DAMAGE", foe, me, 10, -1, 1, 0, 0, 0, false, false, false, false)
    raw("SPELL_DAMAGE", foe, me, 133, "Fireball", 4, hp + 50, -1, 4, 0, 0, 0, false, nil, nil)
    local id
    local f = CreateFrame("Frame")
    f:RegisterEvent("COMBAT_LOG_EVENT_UNFILTERED")
    f:SetScript("OnEvent", function() if arg2 == "UNIT_DIED" and arg8 == me then id = arg12 end end)
    raw("UNIT_DIED", "0x0000000000000000", me)
    f:UnregisterAllEvents()
    check("the player's death carries a recap ID", type(id) == "number" and id > 0, id)
    check("HasRecapEvents", C_DeathRecap.HasRecapEvents(id))
    local ev = C_DeathRecap.GetRecapEvents()
    check_eq("both hits, newest first", ev and table.getn(ev), 2)
    check_eq("then the swing", ev and ev[2] and ev[2].event, "SWING_DAMAGE")
    check_eq("its spell", ev and ev[1] and ev[1].spellId, 133)
    check_eq("its overkill", ev and ev[1] and ev[1].overkill, 50)
    check_eq("its currentHP", ev and ev[1] and ev[1].currentHP, hp)
    check_eq("max health", C_DeathRecap.GetRecapMaxHealth(id), UnitHealthMax("player"))
    check("the link", string.find(C_DeathRecap.GetRecapLink(id), "|Hdeath:" .. id .. "|h", 1, true) ~= nil)
    check_eq("an unknown recap links the plain text", C_DeathRecap.GetRecapLink(99999), DEATH_RECAP_TEXT)
    check_eq("an unknown recap has no events", C_DeathRecap.GetRecapEvents(99999), nil)
end })

-- map/Areas.cpp, Overlays.cpp, MapExploration.cpp, WorldSize.cpp, Coordinates.cpp: zone reads
-- off WorldMapArea, WorldMapOverlay and AreaTable, by AreaTable id (Elwynn Forest, 12).
test("C_Map: area ids, overlays, world size, rect on the continent", { function()
    check_eq("GetAreaInfo", C_Map.GetAreaInfo(12), "Elwynn Forest")
    check_eq("GetAreaInfo of no area", C_Map.GetAreaInfo(999999), nil)
    check_eq("GetAreas", C_Map.GetAreas()[12], "Elwynn Forest")
    check_eq("GetMapAreaIDs by art folder", C_Map.GetMapAreaIDs()["Elwynn"], 12)
    local ov = C_Map.GetMapOverlays(12)
    need("Elwynn has overlays", type(ov) == "table" and table.getn(ov) > 0, ov)
    local o = ov[1]
    check("an overlay's texture path is under its zone's folder",
        string.find(o.texturePath, "^Interface\\WorldMap\\Elwynn\\") ~= nil, o.texturePath)
    check("its hit rect and area", o.hitRectRight > o.hitRectLeft and o.areaID > 0
        and o.areaIDs[1] == o.areaID, { o.hitRectLeft, o.hitRectRight, o.areaID })
    need("its tiles resolve against the art", table.getn(o.tiles) > 0, o.tileCols)
    check_eq("a tile's file", o.tiles[1].file, o.texturePath .. "1")
    check_eq("fileDataIDs follow the tiles", o.fileDataIDs[1], o.tiles[1].file)
    local ex, un = C_MapExplorationInfo.GetExploredMapTextures(12),
        C_MapExplorationInfo.GetUnexploredMapTextures(12)
    check_eq("explored and unexplored split the overlays", table.getn(ex) + table.getn(un), table.getn(ov))
    check_eq("no zone, no overlays", table.getn(C_Map.GetMapOverlays(999999)), 0)
    local w, h = C_Map.GetMapWorldSize(12)
    check("GetMapWorldSize in yards", w and h and math.abs(w - 3470.8) < 1 and math.abs(h - 2314.6) < 1, { w, h })
    local l, r, t, b = C_Map.GetMapRectOnMap(12)
    check("GetMapRectOnMap on Eastern Kingdoms", l and l > 0 and r < 1 and l < r and t > 0 and b < 1 and t < b,
        { l, r, t, b })
    check_eq("GetMapRectOnMap of no map", C_Map.GetMapRectOnMap(999999), nil)
end })

test("SetHyperlinkCompareItem and IsEquippedItem", { function()
    local slot, link
    for s = 1, 19 do
        link = GetInventoryItemLink("player", s)
        if link and s ~= 4 and s ~= 19 then slot = s; break end
    end
    need("the rig wears something", slot)
    local tip = ShoppingTooltip1
    tip:SetOwner(UIParent, "ANCHOR_NONE")
    check_eq("an item for a worn slot fills the tooltip", tip:SetHyperlinkCompareItem(link, 1, nil, nil), 1)
    check_eq("led by the grey header", ShoppingTooltip1TextLeft1:GetText(), CURRENTLY_EQUIPPED)
    check("then the worn item", tip:NumLines() > 1 and ShoppingTooltip1TextLeft2:GetText() ~= nil)
    check("which is worn", tip:IsEquippedItem())
    check_eq("offset 3 is the merchant case vanilla has none of", tip:SetHyperlinkCompareItem(link, 3), nil)
    check("a non-string link is refused", not pcall(tip.SetHyperlinkCompareItem, tip, {}))
    tip:SetHyperlink("item:" .. HEARTHSTONE .. ":0:0:0")
    check("a hearthstone is not worn", not tip:IsEquippedItem())
    tip:Hide()
end })

test("GameTooltip:GetUnitGUID", { function()
    GameTooltip:SetOwner(UIParent, "ANCHOR_NONE")
    GameTooltip:SetUnit("player")
    local name, guid = GameTooltip:GetUnitGUID()
    check_eq("the unit's name", name, UnitName("player"))
    check_eq("its guid", guid, UnitGUID("player"))
    GameTooltip:SetHyperlink("item:" .. HEARTHSTONE .. ":0:0:0")
    check_eq("an item tooltip has no unit", GameTooltip:GetUnitGUID(), nil)
    GameTooltip:Hide()
end })

-- ClassicAPI's load-on-demand developer tools, which /dump, /fstack and /etrace load.
local function collect_errors(c)
    c.errors = {}
    c.prev_handler = geterrorhandler()
    seterrorhandler(function(e) table.insert(c.errors, tostring(e) .. " @ " .. (debugstack and debugstack() or "")) end)
end
local function restore_errors(c) seterrorhandler(c.prev_handler) end

test("ClassicAPI_DebugTools and ClassicAPI_EventTrace load and run", {
    function(c)
        collect_errors(c)
        local ok, why = LoadAddOn("ClassicAPI_DebugTools")
        check("DebugTools loads", ok, why)
        local ok2, why2 = LoadAddOn("ClassicAPI_EventTrace")
        check("DevTools_Dump is there", type(DevTools_Dump) == "function")
        local said = {}
        local stock = DEFAULT_CHAT_FRAME.AddMessage
        DEFAULT_CHAT_FRAME.AddMessage = function(self, m, ...) table.insert(said, m) end
        local okd, err = pcall(DevTools_Dump, { a = 1, b = { "x" } })
        DEFAULT_CHAT_FRAME.AddMessage = stock
        check("DevTools_Dump runs", okd, err)
        check("and prints", table.getn(said) > 0, said)
        SlashCmdList["EVENTTRACE"]("")
        SlashCmdList["FRAMESTACK"]("")
    end,
    wait(1),
    function(c)
        SlashCmdList["FRAMESTACK"]("")
        SlashCmdList["EVENTTRACE"]("")
        check("GetFunctionCPUUsage with profiling off", select(2, GetFunctionCPUUsage(print)) == 0)
    end,
    wait(0.5),
    function(c)
        restore_errors(c)
        check_eq("no Lua errors", table.getn(c.errors), 0)
        for i = 1, math.min(2, table.getn(c.errors)) do (ProbeLog or print)("ERRSTACK " .. string.gsub(c.errors[i], "\n", " | ")) end
    end,
})
