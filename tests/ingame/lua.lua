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
