-- ClassicAPI's Lua layer: the later clients' string functions and syntax, C_Timer
-- (time/Timer.cpp), mixins and callback registries, hooksecurefunc.

local function count(...) return arg.n end

test("strings: select, strsplit, strjoin, strtrim, match, gmatch, method calls", { function()
    check_eq("select('#', ...)", select("#", 1, nil, 3), 3)
    check_eq("select(2, ...)", select(2, "a", "b", "c"), "b")
    local a, b, c = strsplit(",", "x,y,z")
    check("strsplit", a == "x" and b == "y" and c == "z", { a, b, c })
    check_eq("strsplit with a limit", select(2, strsplit(",", "x,y,z", 2)), "y,z")
    check_eq("strjoin", strjoin("-", "a", "b", "c"), "a-b-c")
    check_eq("strtrim", strtrim("  pad \t"), "pad")
    check_eq("string.match", string.match("abc123", "%d+"), "123")
    check_eq("string.match's captures", select(2, string.match("k=v", "(%w)=(%w)")), "v")
    local seen = ""
    for w in string.gmatch("one two", "%a+") do seen = seen .. w .. ";" end
    check_eq("string.gmatch", seen, "one;two;")
    check_eq("a string's methods", ("hello"):upper(), "HELLO")
    check_eq("(\"x\"):match", ("v1.2"):match("%d+"), "1")
end })

-- The later syntax compiles: #, %, and ... as an expression in a vararg function.
test("Lua 5.1 syntax: #, % and ...", { function()
    local f = loadstring("local t = { 1, 2, 3 } local function n(...) return select('#', ...) end "
        .. "return #t, 7 % 3, n('a', nil, 'c')")
    need("the chunk compiles", f ~= nil)
    local n, m, v = f()
    check_eq("#", n, 3)
    check_eq("%", m, 1)
    check_eq("... in a function", v, 3)
end })

TT = {}
test("C_Timer: After, NewTimer, NewTicker, Cancel", {
    function(c)
        TT.after, TT.timer, TT.ticks = 0, 0, 0
        C_Timer.After(0.1, function() TT.after = TT.after + 1 end)
        c.timer = C_Timer.NewTimer(0.1, function() TT.timer = TT.timer + 1 end)
        c.ticker = C_Timer.NewTicker(0.1, function(h) TT.ticks = TT.ticks + 1 TT.handle = h end, 3)
        c.cancelled = C_Timer.NewTimer(0.1, function() TT.cancelled = true end)
        c.cancelled:Cancel()
        check_eq("IsCancelled", c.cancelled:IsCancelled(), true)
        check_eq("a timer not cancelled", c.timer:IsCancelled(), false)
        return 0.6
    end,
    function(c)
        check_eq("After ran once", TT.after, 1)
        check_eq("NewTimer ran once", TT.timer, 1)
        check_eq("NewTicker ran its 3 iterations", TT.ticks, 3)
        check("the ticker's callback gets its handle", TT.handle == c.ticker, TT.handle)
        check_eq("the cancelled timer did not run", TT.cancelled, nil)
    end,
})

-- A callback that arms itself with After(0) runs once a frame: pfUI's solo auto-loot retries
-- LootSlot through RunNextFrame on LOOT_BIND_CONFIRM, which fires inside the call, and a timer
-- armed in the pass that runs it used to run in that same pass, forever.
test("C_Timer.After(0) from a callback waits for the next frame", {
    function(c)
        TT.again = 0
        local function again()
            TT.again = TT.again + 1
            if TT.again < 1000 then RunNextFrame(again) end
        end
        RunNextFrame(again)
    end,
    function(c) end,
    function(c) end,
    function(c)
        check("a few frames ran it a few times", TT.again >= 1 and TT.again <= 5, TT.again)
    end,
})

test("mixins, callback registries, hooksecurefunc", { function()
    local M = { Hello = function(self) return "hi " .. self.n end }
    local o = CreateFromMixins(M)
    o.n = "o"
    check_eq("CreateFromMixins", o:Hello(), "hi o")
    local p = Mixin({ n = "p" }, M)
    check_eq("Mixin", p:Hello(), "hi p")

    local got
    local owner = {}
    EventRegistry:RegisterCallback("OctoTest.Event", function(own, x) got = { own, x } end, owner)
    EventRegistry:TriggerEvent("OctoTest.Event", 42)
    check("EventRegistry passes the owner and the arguments", got and got[1] == owner and got[2] == 42, got)
    EventRegistry:UnregisterCallback("OctoTest.Event", owner)
    got = nil
    EventRegistry:TriggerEvent("OctoTest.Event", 43)
    check_eq("unregistered", got, nil)

    OctoTestHooked = function(x) return x * 2 end
    local saw
    hooksecurefunc("OctoTestHooked", function(x) saw = x end)
    check_eq("the hooked function's own answer", OctoTestHooked(5), 10)
    check_eq("the hook ran after, with the arguments", saw, 5)
    local t = { f = function() return 1 end }
    local hit
    hooksecurefunc(t, "f", function() hit = true end)
    t.f()
    check_eq("hooksecurefunc on a table", hit, true)

    check_eq("IsLoggedIn", IsLoggedIn(), true)
    check_eq("IsInRaid", IsInRaid(), false)
end })

-- coroutine/Library.cpp: 5.1's coroutine table over the client's 5.0 threads.
test("coroutine: create, resume, yield, status, wrap, running", { function(c)
    local co = coroutine.create(function(a, b)
        local c = coroutine.yield(a + b, coroutine.status(coroutine.running()))
        return c * 2
    end)
    check_eq("type", type(co), "thread")
    check_eq("a new coroutine is suspended", coroutine.status(co), "suspended")
    local ok, sum, st = coroutine.resume(co, 1, 2)
    check("the first resume yields", ok == true and sum == 3 and st == "running", { ok, sum, st })
    local ok2, r = coroutine.resume(co, 5)
    check("the second resume returns", ok2 == true and r == 10, { ok2, r })
    check_eq("then dead", coroutine.status(co), "dead")
    check_eq("a dead one refuses", select(2, coroutine.resume(co)), "cannot resume dead coroutine")
    check_eq("running on the main thread", coroutine.running(), nil)
    local seen = ""
    for v in coroutine.wrap(function() for i = 1, 3 do coroutine.yield(i) end end) do
        seen = seen .. v
    end
    check_eq("wrap as an iterator", seen, "123")
    local okc, e = pcall(coroutine.create, string.len)
    check("a C function is refused", not okc and string.find(e, "Lua function expected") ~= nil, e)
    -- A body that yields between frames, as Aegis_Pathfinder spreads its guide loading.
    local f = CreateFrame("Frame")
    local job = coroutine.create(function()
        local t = {}
        for i = 1, 3 do t[i] = i coroutine.yield() end
        return t[1] + t[2] + t[3]
    end)
    c.steps = 0
    f:SetScript("OnUpdate", function()
        local _, v = coroutine.resume(job)
        c.steps = c.steps + 1
        c.result = v
        if coroutine.status(job) == "dead" then f:SetScript("OnUpdate", nil) end
    end)
end, until_(function(c) return c.result == 6 end, 3, "the coroutine finished across frames"),
function(c)
    check_eq("resumed once a frame", c.steps, 4)
end })
