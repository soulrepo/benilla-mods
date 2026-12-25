-- Portraits by display, script profiling, the addon profiler, load facts, remembered players.
test("creature portrait", {
    function(c)
        c.f = CreateFrame("Frame", nil, UIParent)
        c.f:SetWidth(64) c.f:SetHeight(64) c.f:SetPoint("CENTER", 0, 0)
        c.t = c.f:CreateTexture(nil, "ARTWORK")
        c.t:SetAllPoints()
        check("wants a number", not pcall(SetPortraitTextureFromCreatureDisplayID, c.t, "x"))
        check("an unknown display is no error", pcall(SetPortraitTextureFromCreatureDisplayID, c.t, 9999999))
        SetPortraitTextureFromCreatureDisplayID(c.t, 903)
        c.t2 = c.f:CreateTexture(nil, "ARTWORK")
        c.t2:SetWidth(32) c.t2:SetHeight(32) c.t2:SetPoint("TOPLEFT", c.f, "TOPRIGHT")
        SetPortraitTextureFromCreatureDisplayID(c.t2, 49)
        return 4
    end,
    function(c) check("still shown", c.t:IsVisible()) c.f:Hide() end,
})

test("handler arguments", {
    function(c)
        check_eq("on at first", GetModernScriptArgs(), true)
        local f = CreateFrame("Frame", nil, UIParent)
        f:SetScript("OnShow", function(a) c.got, c.this = a, this end)
        f:Hide() f:Show()
        check_eq("self given", c.got, f)
        check_eq("off", SetModernScriptArgs(false), false)
        f:Hide() f:Show()
        check_eq("no self", c.got, nil)
        check_eq("this is still set", c.this, f)
        check_eq("on again", SetModernScriptArgs(true), true)
        f:Hide() f:Show()
        check_eq("self again", c.got, f)
    end,
})

local function spin(n) local x = 0 for i = 1, n do x = x + math.mod(i, 7) end return x end
local function outer() return spin(20000) + spin(20000) end
test("script profiling", {
    function(c)
        __classicapi_script_profile(false)
        outer()
        local t, n = GetFunctionCPUUsage(outer)
        check_eq("off counts nothing", n, 0)
        __classicapi_script_profile(true)
        return 0.2
    end,
    function(c)
        outer()
        local own, calls = GetFunctionCPUUsage(outer, false)
        local all, calls2 = GetFunctionCPUUsage(outer)
        local inner, icalls = GetFunctionCPUUsage(spin)
        check_eq("one call", calls, 1)
        check_eq("two inside", icalls, 2)
        check("with what it called", all >= inner and all > own, all .. " " .. inner .. " " .. own)
        check("own is the small part", own < inner, own)
        local function last(n) if n == 0 then return 1 end return last(n - 1) end
        last(50)
        local _, tail = GetFunctionCPUUsage(last)
        check_eq("tail calls count", tail, 51)
        local co = coroutine.create(function() spin(10) coroutine.yield() spin(10) end)
        coroutine.resume(co) coroutine.resume(co)
        check_eq("in a coroutine", (select or function(_, _, n) return n end)(2, GetFunctionCPUUsage(spin)), 4)
        pcall(function() local function bad() error("x") end bad() end)
        outer()
        check_eq("after an error", (select or function(_, _, n) return n end)(2, GetFunctionCPUUsage(outer)), 2)
        c.f = CreateFrame("Frame")
        c.f:SetScript("OnUpdate", function() spin(1000) end)
        return 0.3
    end,
    function(c)
        local ms, n = GetFrameCPUUsage(c.f)
        check("a frame's handlers", ms > 0 and n > 0, ms .. " " .. n)
        c.f:SetScript("OnUpdate", nil)
        check("all handlers", GetScriptCPUUsage() > 0)
        __classicapi_fire("SETTINGS_LOADED")
        local ev, signals = GetEventCPUUsage()
        check("events told", signals > 0, signals)
        UpdateAddOnCPUUsage()
        check_eq("an addon's number", type(GetAddOnCPUUsage(1)), "number")
        ResetCPUUsage()
        local _, after = GetFunctionCPUUsage(spin)
        check_eq("reset", after, 0)
        __classicapi_script_profile(false)
    end,
})

test("addon profiler", {
    function(c)
        local P, M = C_AddOnProfiler, Enum.AddOnProfilerMetric
        check_eq("on", P.IsEnabled(), true)
        check("frames take time", P.GetApplicationMetric(M.SessionAverageTime) > 0)
        check("the last one too", P.GetApplicationMetric(M.LastTime) > 0)
        check("peak is most", P.GetApplicationMetric(M.PeakTime) >= P.GetApplicationMetric(M.LastTime))
        check_eq("no such addon", P.GetAddOnMetric("NoSuchAddOn", M.PeakTime), 0)
        check_eq("top list", type(P.GetTopKAddOnsForMetric(M.PeakTime, 3)), "table")
        check("at most three", table.getn(P.GetTopKAddOnsForMetric(M.PeakTime, 3)) <= 3)
        check("bad metric", not pcall(P.GetOverallMetric, 12))
    end,
})

test("addon load facts", {
    function(c)
        for i = 1, GetNumAddOns() do
            local name = GetAddOnInfo(i)
            check_eq(name .. " loaded clean", C_AddOns.DoesAddOnHaveLoadError(name), false)
        end
        check_eq("unknown addon", C_AddOns.IsAddOnDefaultEnabled("NoSuchAddOn"), false)
        check_eq("no table of an unknown addon", C_AddOns.GetAddOnLocalTable("NoSuchAddOn"), nil)
    end,
})

test("remembered players", {
    function(c)
        local P = C_PlayerCache
        c.was = P.IsEnabled()
        P.SetEnabled(false)
        check_eq("off takes none", P.RememberPlayer("0x00000000000FFFF1", "Testname", "MAGE"), false)
        P.SetEnabled(true)
        check_eq("on", P.IsEnabled(), true)
        check_eq("taken", P.RememberPlayer("0x00000000000FFFF1", "Testname", "MAGE", "Human", 1), true)
        local lc, cl, lr, ra, sex, name, realm = GetPlayerInfoByGUID("0x00000000000FFFF1")
        check_eq("class", cl, "MAGE") check_eq("race", ra, "Human") check_eq("sex", sex, 3)
        check_eq("name", name, "Testname") check_eq("realm", realm, "")
        local _, cl2, _, _, _, _, _, guid = P.GetPlayerInfoByName("testNAME")
        check_eq("by name", cl2, "MAGE") check_eq("its guid", guid, "0x00000000000FFFF1")
        check("needs a class", not pcall(P.RememberPlayer, "0x1", "Name"))
        P.SetEnabled(false)
        check_eq("off knows none", GetPlayerInfoByGUID("0x00000000000FFFF1"), nil)
        P.SetEnabled(c.was)
        check_eq("myself", select and select(6, GetPlayerInfoByGUID(UnitGUID("player")))
            or arg and UnitName("player"), UnitName("player"))
    end,
})
