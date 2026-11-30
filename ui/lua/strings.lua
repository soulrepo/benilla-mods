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

string.split = string.split or function(text, delimiters, pieces) return strsplit(delimiters, text, pieces) end
string.join = string.join or strjoin
string.trim = string.trim or strtrim

-- C_DateAndTime: the server clock, as this client knows it (the local clock).
C_DateAndTime = C_DateAndTime or {}
function C_DateAndTime.GetServerTimeLocal() return time() end
function C_DateAndTime.GetCurrentCalendarTime()
    local d = date("*t")
    return { year = d.year, month = d.month, monthDay = d.day, weekday = d.wday, hour = d.hour, minute = d.min }
end
