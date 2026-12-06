-- nampower's spell queue: a press inside the last part of a cast, the GCD or a channel is held and
-- cast when it ends (SPELL_QUEUE_EVENT 2 = NORMAL_QUEUED, 3 = NORMAL_QUEUE_POPPED).

local FB = "Frostbolt(Rank 1)" -- 1.0 s with Improved Frostbolt; the GCD (1.5 s) is longer
local QUEUED, POPPED = 2, 3
local function is(code) return function(a) return a[1] == code end end
listen("SPELL_QUEUE_EVENT", "SPELL_FAILED_SELF", "SPELL_START_SELF", "SPELL_CAST_EVENT")

test("a press in the window is queued and cast when the GCD ends", {
    refresh(), target_mob(),
    function() CastSpellByName(FB) end,
    cast_end_minus(250),
    mark(),
    function() CastSpellByName(FB) end,
    expect("q", "SPELL_QUEUE_EVENT", is(QUEUED), 0.5),
    expect("p", "SPELL_QUEUE_EVENT", is(POPPED), 2),
    expect("start", "SPELL_START_SELF", function(a) return a[2] == 116 end, 2),
    function(c)
        check("SPELL_QUEUE_EVENT queued (2, 116)", c.q and c.q.args[2] == 116, c.q and c.q.args)
        check("SPELL_QUEUE_EVENT popped (3, 116)", c.p and c.p.args[2] == 116, c.p and c.p.args)
        check("the queued Frostbolt starts", c.start ~= nil)
        local f = events_since(c.t, "SPELL_FAILED_SELF")
        check("nothing was interrupted", table.getn(f) == 0, f[1] and f[1].args)
        return 1.5
    end,
})

test("a press before the window is not queued", {
    refresh(), target_mob(),
    function() CastSpellByName(FB) end,
    until_(function() return cast_end() ~= nil end, 1, "the Frostbolt casts"),
    mark(),
    function() CastSpellByName(FB) return 2 end, -- right after the start: 1.5 s left, the window is 0.5 s
    function(c) check("no SPELL_QUEUE_EVENT", table.getn(events_since(c.t, "SPELL_QUEUE_EVENT")) == 0) end,
})

test("QueueSpellByName holds an instant until the cast and the GCD end", {
    refresh(), target_mob(),
    function() CastSpellByName(FB) end,
    mark(),
    function() QueueSpellByName("Fire Blast") end,
    expect("q", "SPELL_QUEUE_EVENT", is(QUEUED), 0.5),
    expect("p", "SPELL_QUEUE_EVENT", is(POPPED), 3),
    function(c)
        check("Fire Blast queued at once", c.q and c.q.args[2] == 10199, c.q and c.q.args)
        check("popped after the GCD", c.p and c.p.time - c.t >= 1.3, c.p and (c.p.time - c.t))
        check("the Frostbolt was not interrupted", table.getn(events_since(c.t, "SPELL_FAILED_SELF")) == 0)
        return 1.5
    end,
})

test("CastSpellByNameNoQueue is not queued", {
    refresh(), target_mob(),
    function() CastSpellByName(FB) end,
    cast_end_minus(250),
    mark(),
    function() CastSpellByNameNoQueue(FB) return 1.5 end,
    function(c) check("no SPELL_QUEUE_EVENT", table.getn(events_since(c.t, "SPELL_QUEUE_EVENT")) == 0) end,
})

-- A channel ends here at its expected end (less a share of the latency) once a spell is queued,
-- not at the server's last update, which comes later.
test("a press in the last part of a channel is cast at the channel's end", {
    refresh(), mark(),
    function() CastSpellByName("Evocation") end,
    expect("start", "SPELL_CHANNEL_START", nil, 2),
    function(c) need("Evocation channels", c.start and c.start.args[1] == 12051, c.start and c.start.args) end,
    cast_end_minus(1000, 12),
    mark("tq"),
    function() CastSpellByName("Arcane Intellect", 1) end,
    expect("q", "SPELL_QUEUE_EVENT", is(QUEUED), 0.5, "tq"),
    expect("p", "SPELL_QUEUE_EVENT", is(POPPED), 3, "tq"),
    expect("cast", "SPELL_CAST_EVENT", function(a) return a[2] == 10157 end, 1, "tq"),
    function(c)
        check("Arcane Intellect queued in the channel", c.q and c.q.args[2] == 10157, c.q and c.q.args)
        local at = c.p and (c.p.time - c.start.time)
        check("popped at the channel's 8 s end", at and math.abs(at - 8) < 0.15, at)
        check("Arcane Intellect cast after the channel", c.cast and c.cast.args[1] == 1, c.cast and c.cast.args)
    end,
    wait(1.6), -- the queued cast's GCD
})

-- Arcane Missiles (Rank 1) ticks every second for 3 s (Evocation has no ticks: its one tick is its
-- end). The wolf is frozen and immune, so neither its blows nor its death cut the channel.
local AM = "Arcane Missiles(Rank 1)"
local function missiles_started(at)
    return {
        refresh(), target_mob(), hold_mob(true), mark(),
        function() CastSpellByName(AM) end,
        expect("s", "SPELL_CHANNEL_START", function(a) return a[1] == 5143 end, 2),
        function(c) need("Arcane Missiles channels", c.s ~= nil) end,
        until_(function(c) return GetTime() - c.s.time >= at end, 3),
        mark("tq"),
    }
end
local function popped_at_tick(spell, tick)
    return {
        expect("q", "SPELL_QUEUE_EVENT", is(QUEUED), 0.3, "tq"),
        expect("p", "SPELL_QUEUE_EVENT", is(POPPED), 2, "tq"),
        function(c)
            check("queued at once", c.q and c.q.args[2] == spell, c.q and c.q.args)
            local at = c.p and (c.p.time - c.s.time)
            check("popped at the " .. tick .. " s tick (less the buffer)", at and at > tick - 0.2 and at <= tick + 0.05, at)
            return 2
        end,
    }
end

test("ChannelStopCastingNextTick: the next press ends the channel at its next tick", {
    missiles_started(1.4),
    function() ChannelStopCastingNextTick() CastSpellByName("Fire Blast") end,
    popped_at_tick(10199, 2),
})

test("without it a press outside the channel's window is dropped", {
    missiles_started(1.2), -- 1.8 s left, the window is 1.5 s
    function() CastSpellByName("Fire Blast") return 0.3 end,
    function(c)
        check("no SPELL_QUEUE_EVENT", table.getn(events_since(c.tq, "SPELL_QUEUE_EVENT")) == 0)
        local ci = GetCastInfo()
        check("still channeling", ci and ci.spellId == 5143, ci)
        return 2
    end,
})

test("NP_DoubleCastToEndChannelEarly: a second press within 350 ms ends the channel at its next tick", {
    function() SetCVar("NP_DoubleCastToEndChannelEarly", "1") end,
    missiles_started(1.4),
    function() CastSpellByName(AM) return 0.1 end,
    function() CastSpellByName(AM) end,
    popped_at_tick(5143, 2),
    function() SetCVar("NP_DoubleCastToEndChannelEarly", "0") end,
})
