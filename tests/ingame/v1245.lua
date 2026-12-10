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
