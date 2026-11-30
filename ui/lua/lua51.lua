-- The Lua 5.1 library pieces ClassicAPI backports and 5.1-era addons call, over 1.12's 5.0.
-- Written in 5.0 (the file runs before the parser patch matters to anyone).

-- _G: 1.12 has none; later clients' code reads globals through it.
_G = _G or getfenv(0)

-- select(n, ...) / select("#", ...)
if not select then
    function select(n, ...)
        if n == "#" then return arg.n end
        n = tonumber(n)
        if not n then error("bad argument #1 to 'select' (number expected)", 2) end
        if n < 0 then n = arg.n + n + 1 end
        if n < 1 then error("bad argument #1 to 'select' (index out of range)", 2) end
        local out = {}
        for i = n, arg.n do out[i - n + 1] = arg[i] end
        out.n = arg.n - n + 1
        return unpack(out)
    end
end

-- unpack(t, i, j): 5.1's range form; 5.0's takes the table alone.
do
    local stock = unpack
    function unpack(t, i, j)
        if i == nil and j == nil then return stock(t) end
        i, j = i or 1, j or table.getn(t)
        if i > j then return end
        -- a copy of the range, unpacked whole: no recursion, so long ranges fit the stack
        local part, n = {}, 0
        for k = i, j do
            n = n + 1
            part[n] = t[k]
        end
        table.setn(part, n)
        return stock(part)
    end
end

-- string.match: string.find's captures without the indices (the whole match with none).
if not string.match then
    function string.match(s, pattern, init)
        local r = { string.find(s, pattern, init) }
        if r[1] == nil then return nil end
        if table.getn(r) == 2 then return string.sub(s, r[1], r[2]) end
        table.remove(r, 1)
        table.remove(r, 1)
        return unpack(r)
    end
end
string.gmatch = string.gmatch or string.gfind

-- `a % b` (the parser patch compiles it to this): 5.1's floored modulo.
function __benilla_mod(a, b)
    return a - math.floor(a / b) * b
end

-- 5.1 aliases that addons reach for.
math.huge = math.huge or 1 / 0
math.fmod = math.fmod or math.mod
math.modf = math.modf or function(x) local i = (x >= 0) and math.floor(x) or math.ceil(x); return i, x - i end
if not math.fmod then math.fmod = math.mod end
if not table.wipe and wipe then table.wipe = wipe end

-- ("x"):upper(): every string indexes the string library.
-- (The VM patch lets setmetatable take a string for this.)
pcall(setmetatable, "", { __index = string })
