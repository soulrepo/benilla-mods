-- ClassicAPI's object helpers: Mixin, CreateFromMixins, CreateAndInitFromMixin, and the table
-- helpers that go with them. Lua 5.0 (`arg` for varargs).

function Mixin(object, ...)
    if type(object) ~= "table" then error("Usage: Mixin(object, ...)", 2) end
    for i = 1, arg.n do
        local m = arg[i]
        if type(m) == "table" then
            for k, v in pairs(m) do object[k] = v end
        end
    end
    return object
end

function CreateFromMixins(...)
    return Mixin({}, unpack(arg))
end

function CreateAndInitFromMixin(mixin, ...)
    local o = CreateFromMixins(mixin)
    o:Init(unpack(arg))
    return o
end

-- wipe(t) / table.wipe(t): clear in place, resetting 5.0's remembered size too.
if not wipe then
    function wipe(t)
        for k in pairs(t) do t[k] = nil end
        if table.setn then pcall(table.setn, t, 0) end
        return t
    end
end
table.wipe = table.wipe or wipe

-- table.count(t) -> total keys, the array run from 1, and the highest integer key.
function table.count(t)
    local total, run, max = 0, 0, 0
    for k in pairs(t) do
        total = total + 1
        if type(k) == "number" and k > max and math.floor(k) == k then max = k end
    end
    while t[run + 1] ~= nil do run = run + 1 end
    return total, run, max
end
