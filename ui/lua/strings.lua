-- ClassicAPI's string globals (later clients'): strsplit, strjoin, strconcat, strtrim,
-- string.split/join/trim. Lua 5.0. Loaded before grom's helper files, which build on them.

local find, sub, gsub = string.find, string.sub, string.gsub

-- strsplit(delimiters, text[, pieces]): split on any one of the delimiter characters; with
-- `pieces`, the last piece keeps the rest of the text.
function strsplit(delimiters, text, pieces)
    if type(delimiters) ~= "string" or type(text) ~= "string" then
        error("Usage: strsplit(\"delimiter\", \"subject\"[, pieces])", 2)
    end
    local class = "[" .. gsub(delimiters, "([%^%]%-%%])", "%%%1") .. "]"
    local out, n, pos = {}, 0, 1
    pieces = tonumber(pieces)
    while true do
        if pieces and n + 1 >= pieces then break end
        local s, e = find(text, class, pos)
        if not s then break end
        n = n + 1
        out[n] = sub(text, pos, s - 1)
        pos = e + 1
    end
    n = n + 1
    out[n] = sub(text, pos)
    out.n = n
    return unpack(out)
end

function strjoin(delimiter, ...)
    local parts = {}
    for i = 1, arg.n do parts[i] = tostring(arg[i]) end
    return table.concat(parts, delimiter or "")
end

function strconcat(...)
    local parts = {}
    for i = 1, arg.n do parts[i] = tostring(arg[i]) end
    return table.concat(parts)
end

function strtrim(text, chars)
    if type(text) ~= "string" then return text end
    local class = chars and ("[" .. gsub(chars, "([%^%]%-%%])", "%%%1") .. "]") or "%s"
    text = gsub(text, "^" .. class .. "+", "")
    text = gsub(text, class .. "+$", "")
    return text
end

-- The string-table twins are the globals themselves (StringLib.cpp's aliases): `(" "):split(s)`
-- splits s on the space.
string.split = strsplit
string.join = strjoin
string.trim = strtrim
string.concat = strconcat

-- strsplittable(sep, str[, pieces]): strsplit's pieces as one array.
function strsplittable(delimiters, text, pieces)
    if (type(delimiters) ~= "string" and type(delimiters) ~= "number")
        or (type(text) ~= "string" and type(text) ~= "number") then
        error("Usage: strsplittable(\"separators\", str [, pieces])", 2)
    end
    return { strsplit(tostring(delimiters), tostring(text), tonumber(pieces)) }
end

-- string.reverse / strrev: the bytes reversed (5.1).
function string.reverse(s)
    s = tostring(s)
    local out, n = {}, string.len(s)
    for i = n, 1, -1 do out[n - i + 1] = string.sub(s, i, i) end
    return table.concat(out)
end
strrev = string.reverse

-- The pattern pair's short globals.
gmatch = string.gmatch
strmatch = string.match

-- strreplace(str, find, replace): plain-text replace, (result, count); an empty find changes
-- nothing.
function strreplace(str, what, repl)
    if type(str) == "number" then str = tostring(str) end
    if type(what) == "number" then what = tostring(what) end
    if type(repl) == "number" then repl = tostring(repl) end
    if type(str) ~= "string" or type(what) ~= "string" or type(repl) ~= "string" then
        error("Usage: strreplace(str, find, replace)", 2)
    end
    local wl = string.len(what)
    if wl == 0 then return str, 0 end
    local out, count, pos = {}, 0, 1
    while true do
        local s, e = find(str, what, pos, true)
        if not s then break end
        table.insert(out, sub(str, pos, s - 1))
        table.insert(out, repl)
        count = count + 1
        pos = e + 1
    end
    table.insert(out, sub(str, pos))
    return table.concat(out), count
end

-- strlenutf8(s): code points, not bytes (SStrLenUTF8: every byte that is not a continuation).
function strlenutf8(s)
    if type(s) ~= "string" and type(s) ~= "number" then error("Usage: strlenutf8(string)", 2) end
    local _, n = gsub(tostring(s), "[^\128-\191]", "")
    return n
end

-- strcmputf8i(a, b): SStrCmpUTF8I, upstream's Text::Utf8::CompareI: the first difference of the
-- code points folded upper (ASCII, Latin-1, oe, and Cyrillic with Yo kept beside Ye).
do
    local byte = string.byte
    local function lead_len(b)
        if b < 192 then return 1 elseif b < 224 then return 2 elseif b < 240 then return 3
        elseif b < 248 then return 4 elseif b < 252 then return 5 else return 6 end
    end
    local OFFSETS = { 0, 12416, 925824, 63447168, 4194836608, 2181570688 }
    -- The folded code at i, and the next index; nil when the text ends mid-sequence.
    local function next_upper(s, i, len)
        local b = byte(s, i)
        if not b then return 0, i end
        local bytes = lead_len(b)
        local code = 0
        for k = 0, bytes - 1 do
            local c = byte(s, i + k)
            if not c then return 0, len + 1 end
            code = code * 64 + c
        end
        code = code - OFFSETS[bytes]
        if code > 65535 or code < 0 then code = 65533 end
        local ch = code
        if bytes == 1 then
            if ch >= 97 and ch <= 122 then ch = ch - 32 end
        elseif bytes == 2 then
            if ch >= 224 and ch <= 254 then ch = ch - 32
            elseif ch == 339 then ch = 338
            elseif ch == 1025 or ch == 1105 then ch = 1045
            elseif ch >= 1040 and ch <= 1045 then ch = ch - 1
            elseif ch >= 1072 and ch <= 1103 then ch = ch - ((ch <= 1077) and 1 or 0) - 32
            end
        end
        return ch, i + bytes
    end
    function strcmputf8i(a, b)
        if (type(a) ~= "string" and type(a) ~= "number") or (type(b) ~= "string" and type(b) ~= "number") then
            error("Usage: strcmputf8i(string1, string2)", 2)
        end
        a, b = tostring(a), tostring(b)
        local la, lb = string.len(a), string.len(b)
        local i, j = 1, 1
        while i <= la or j <= lb do
            local ua, ub
            ua, i = next_upper(a, i, la)
            ub, j = next_upper(b, j, lb)
            if ua ~= ub then return ua - ub end
        end
        return 0
    end
end

-- scrub(...): each argument that is not a boolean, number or string, nil.
function scrub(...)
    for i = 1, arg.n do
        local t = type(arg[i])
        if t ~= "boolean" and t ~= "number" and t ~= "string" then arg[i] = nil end
    end
    return unpack(arg, 1, arg.n)
end

-- difftime(t2[, t1]): seconds from t1 (0) to t2.
function difftime(t2, t1)
    t2 = tonumber(t2)
    if not t2 then error("bad argument #1 to `difftime' (number expected)", 2) end
    return math.floor(t2) - math.floor(tonumber(t1) or 0)
end

-- table.maxn(t): the largest positive number key, 0 with none (5.1).
function table.maxn(t)
    if type(t) ~= "table" then error("bad argument #1 to `maxn' (table expected)", 2) end
    local max = 0
    for k in pairs(t) do
        if type(k) == "number" and k > max then max = k end
    end
    return max
end

-- table.create(arraySizeHint[, nodeSizeHint]): a new table; the hints only size it.
function table.create(arraySize, nodeSize)
    if type(tonumber(arraySize)) ~= "number" or (nodeSize ~= nil and type(tonumber(nodeSize)) ~= "number") then
        error("Usage: local table = table.create(arraySizeHint [, nodeSizeHint])", 2)
    end
    return {}
end

-- table.removemulti(t[, pos[, count]]): count elements (1) from pos (the last) removed, the
-- rest shifted down, the removed returned in order.
function table.removemulti(t, pos, n)
    if type(t) ~= "table" then error("bad argument #1 to `removemulti' (table expected)", 2) end
    local e = table.getn(t)
    pos = math.floor(tonumber(pos) or e)
    n = math.floor(tonumber(n) or 1)
    if e == 0 then return end
    if pos <= 0 or n < 0 or pos > e or pos + n - 1 > e then error("parameters out of bounds", 2) end
    local removed = {}
    for i = pos, pos + n - 1 do removed[i - pos + 1] = rawget(t, i) end
    for i = pos, e - n do rawset(t, i, rawget(t, i + n)) end
    for i = math.max(pos, e - n + 1), e do rawset(t, i, nil) end
    table.setn(t, e - n)
    return unpack(removed, 1, n)
end

-- math.cosh / sinh / tanh (5.1).
do
    local exp = math.exp
    function math.cosh(x) x = tonumber(x) or error("bad argument #1 to `cosh' (number expected)", 2) return (exp(x) + exp(-x)) / 2 end
    function math.sinh(x) x = tonumber(x) or error("bad argument #1 to `sinh' (number expected)", 2) return (exp(x) - exp(-x)) / 2 end
    function math.tanh(x)
        x = tonumber(x) or error("bad argument #1 to `tanh' (number expected)", 2)
        if x > 20 then return 1 elseif x < -20 then return -1 end
        local a, b = exp(x), exp(-x)
        return (a - b) / (a + b)
    end
end

-- C_DateAndTime: the server clock, as this client knows it (the local clock).
C_DateAndTime = C_DateAndTime or {}
function C_DateAndTime.GetServerTimeLocal() return time() end
function C_DateAndTime.GetCurrentCalendarTime()
    local d = date("*t")
    return { year = d.year, month = d.month, monthDay = d.day, weekday = d.wday, hour = d.hour, minute = d.min }
end
