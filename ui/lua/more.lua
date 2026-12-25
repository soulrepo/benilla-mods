-- ClassicAPI v1.26.1's small functions with no game state of their own, or with a native half in
-- ui/more.rs: colors, coin text, calendar arithmetic, hex, CVar facts, the console, chat and group.
-- Lua 5.0.
local function ns(name)
    local t = getglobal(name)
    if type(t) ~= "table" then t = {} setglobal(name, t) end
    return t
end
local floor, mod = math.floor, math.mod
local function is_number(v) return type(v) == "number" or (type(v) == "string" and tonumber(v) ~= nil) end
local function is_string(v) return type(v) == "string" or type(v) == "number" end
local function trunc(v) if v < 0 then return math.ceil(v) end return floor(v) end
local function arg_error(n, name, msg)
    error("bad argument #" .. n .. " to `" .. name .. "' (" .. msg .. ")", 3)
end

-- ── color/Util.cpp ───────────────────────────────────────────────────────────────────────────
-- Degrees for a hue, -1 for none (a gray).
do
    local C = ns("C_ColorUtil")
    local function three(name, letters, f)
        local usage = "Usage: C_ColorUtil." .. name .. "(" .. letters .. ")"
        C[name] = function(a, b, c)
            if not (is_number(a) and is_number(b) and is_number(c)) then error(usage, 2) end
            return f(tonumber(a), tonumber(b), tonumber(c))
        end
    end
    local function turn(h)
        h = mod(h, 360)
        if h < 0 then h = h + 360 end
        return h / 60
    end
    local function luma(l) return math.min(l, 1 - l) end
    three("ConvertRGBToHSV", "r, g, b", function(r, g, b)
        local mx, mn = math.max(r, g, b), math.min(r, g, b)
        local d = mx - mn
        local s = mx <= 0 and 0 or d / mx
        if d <= 0 then return -1, s, mx end
        local h
        if mx == r then h = 60 * mod((g - b) / d, 6)
        elseif mx == g then h = 60 * ((b - r) / d + 2)
        else h = 60 * ((r - g) / d + 4) end
        if h < 0 then h = h + 360 end
        return h, s, mx
    end)
    three("ConvertHSVToRGB", "h, s, v", function(h, s, v)
        if s <= 0 or h < 0 then return v, v, v end
        local hh = turn(h)
        local i = floor(hh)
        local f = hh - i
        local p, q, t = v * (1 - s), v * (1 - s * f), v * (1 - s * (1 - f))
        i = mod(i, 6)
        if i == 0 then return v, t, p
        elseif i == 1 then return q, v, p
        elseif i == 2 then return p, v, t
        elseif i == 3 then return p, q, v
        elseif i == 4 then return t, p, v end
        return v, p, q
    end)
    three("ConvertHSVToHSL", "h, s, v", function(h, s, v)
        local l = v * (1 - s / 2)
        return h, (l <= 0 or l >= 1) and 0 or (v - l) / luma(l), l
    end)
    three("ConvertHSLToHSV", "h, s, l", function(h, s, l)
        local v = l + s * luma(l)
        return h, v <= 0 and 0 or 2 * (1 - l / v), v
    end)
    three("ConvertHSLToRGB", "h, s, l", function(h, s, l)
        if s <= 0 or h < 0 then return l, l, l end
        local c = (1 - math.abs(2 * l - 1)) * s
        local hh = turn(h)
        local x = c * (1 - math.abs(mod(hh, 2) - 1))
        local m = l - c / 2
        local i = mod(floor(hh), 6)
        local r, g, b
        if i == 0 then r, g, b = c, x, 0
        elseif i == 1 then r, g, b = x, c, 0
        elseif i == 2 then r, g, b = 0, c, x
        elseif i == 3 then r, g, b = 0, x, c
        elseif i == 4 then r, g, b = x, 0, c
        else r, g, b = c, 0, x end
        return r + m, g + m, b + m
    end)
    local function byte(t, key, default)
        local v = rawget(t, key)
        v = is_number(v) and tonumber(v) or default
        return floor(math.max(0, math.min(1, v)) * 255 + 0.5)
    end
    local function hex(t)
        return string.format("%02x%02x%02x%02x", byte(t, "a", 1), byte(t, "r", 0), byte(t, "g", 0), byte(t, "b", 0))
    end
    C.GenerateTextColorCode = function(color)
        if type(color) ~= "table" then error("Usage: C_ColorUtil.GenerateTextColorCode(color)", 2) end
        return hex(color)
    end
    C.WrapTextInColor = function(text, color)
        if not is_string(text) or type(color) ~= "table" then
            error("Usage: C_ColorUtil.WrapTextInColor(text, color)", 2)
        end
        return "|c" .. hex(color) .. text .. "|r"
    end
    C.WrapTextInColorCode = function(text, code)
        if not is_string(text) or not is_string(code) then
            error("Usage: C_ColorUtil.WrapTextInColorCode(text, colorCode)", 2)
        end
        return "|c" .. code .. text .. "|r"
    end
end

-- ── currency/CoinText.cpp GetCoinText ────────────────────────────────────────────────────────
function GetCoinText(amount, separator)
    if not is_number(amount) then error("Usage: GetCoinText(amount [,separator])", 2) end
    amount = floor(math.max(0, math.min(4294967295, tonumber(amount))))
    separator = is_string(separator) and separator or ", "
    local out = ""
    local function add(name, fallback, n)
        if n == 0 then return end
        if out ~= "" then out = out .. separator end
        local text = getglobal(name)
        out = out .. string.format(type(text) == "string" and text or fallback, n)
    end
    add("GOLD_AMOUNT", "%d Gold", floor(amount / 10000))
    add("SILVER_AMOUNT", "%d Silver", floor(mod(amount, 10000) / 100))
    add("COPPER_AMOUNT", "%d Copper", mod(amount, 100))
    return out
end
ns("C_CurrencyInfo").GetCoinText = GetCoinText

-- ── time/DateAndTime.cpp ─────────────────────────────────────────────────────────────────────
do
    local D = ns("C_DateAndTime")
    local USAGE = {
        AdjustTimeByDays = "Usage: local newDate = C_DateAndTime.AdjustTimeByDays(date, days)",
        AdjustTimeByMinutes = "Usage: local newDate = C_DateAndTime.AdjustTimeByMinutes(date, minutes)",
        CompareCalendarTime = "Usage: local comparison = C_DateAndTime.CompareCalendarTime(lhsCalendarTime, rhsCalendarTime)",
        GetCalendarTimeFromEpoch = "Usage: local date = C_DateAndTime.GetCalendarTimeFromEpoch(epoch)",
    }
    local INT = "outside of expected range -2147483648 to 2147483647 - "
    local function bad(n, name, msg) error("bad argument #" .. n .. " to `" .. name .. "' (" .. msg .. ")", 4) end
    -- monthDay, month and weekday counted from 0 and the year from 2000, as the client keeps them.
    local FIELDS = { { "monthDay", 0, 1 }, { "month", 0, 1 }, { "weekday", 0, 1 },
        { "year", 1, 2000 }, { "hour", 1, 0 }, { "minute", 1, 0 } }
    local function read(n, t, name)
        local usage = USAGE[name]
        if type(t) ~= "table" then bad(n, name, usage) end
        local function field(key, int, required)
            local v = t[key]
            if v == nil then
                if required then bad(-1, name, "Current Field: [" .. key .. "], " .. usage) end
                return
            end
            local lo, hi = int and -2147483648 or 0, int and 2147483647 or 4294967295
            v = is_number(v) and tonumber(v) or nil
            if not v or not (v >= lo and v <= hi) then
                bad(-1, name, "Current Field: [" .. key .. "], "
                    .. (int and INT or "outside of expected range 0 to 4294967295 - ") .. usage)
            end
            return v
        end
        field("day", false, false)
        local out = {}
        for _, f in ipairs(FIELDS) do
            out[f[1]] = trunc(field(f[1], f[2] == 1, true) - f[3])
        end
        return out
    end
    local function int_arg(n, v, name)
        if v == nil then bad(n, name, USAGE[name]) end
        v = is_number(v) and tonumber(v) or nil
        if not v or not (v >= -2147483648 and v <= 2147483647) then bad(n, name, INT .. USAGE[name]) end
        return trunc(v)
    end
    local function push(t)
        return { day = 0, monthDay = t.monthDay + 1, month = t.month + 1, weekday = t.weekday + 1,
            year = t.year + 2000, hour = t.hour, minute = t.minute }
    end
    -- Days since 1970-01-01 of a civil date (month 0-based), and back.
    local function to_days(y, m, d)
        y = y + floor(m / 12)
        m = m - 12 * floor(m / 12)
        if m < 2 then y = y - 1 end
        local era = floor(y / 400)
        local yoe = y - era * 400
        local mp = m >= 2 and m - 2 or m + 10
        local doy = floor((153 * mp + 2) / 5) + d - 1
        return era * 146097 + yoe * 365 + floor(yoe / 4) - floor(yoe / 100) + doy - 719468
    end
    local function from_seconds(s)
        local days = floor(s / 86400)
        local sec = s - days * 86400
        local z = days + 719468
        local era = floor(z / 146097)
        local doe = z - era * 146097
        local yoe = floor((doe - floor(doe / 1460) + floor(doe / 36524) - floor(doe / 146096)) / 365)
        local doy = doe - (365 * yoe + floor(yoe / 4) - floor(yoe / 100))
        local mp = floor((5 * doy + 2) / 153)
        local month = mp < 10 and mp + 2 or mp - 10
        local wd = days + 4
        return { minute = floor(mod(sec, 3600) / 60), hour = floor(sec / 3600), weekday = wd - 7 * floor(wd / 7),
            monthDay = doy - floor((153 * mp + 2) / 5), month = month,
            year = yoe + era * 400 + (month < 2 and 1 or 0) - 2000 }
    end
    -- The date moves; hour and minute stay. A date with an unset (negative) field stands.
    local function adjust_days(t, days)
        if t.year < 0 or t.month < 0 or t.monthDay < 0 then return end
        local d = from_seconds((to_days(t.year + 2000, t.month, t.monthDay + 1) + days) * 86400)
        t.year, t.month, t.monthDay, t.weekday = d.year, d.month, d.monthDay, d.weekday
    end
    D.AdjustTimeByDays = function(date, days)
        local t = read(1, date, "AdjustTimeByDays")
        adjust_days(t, int_arg(2, days, "AdjustTimeByDays"))
        return push(t)
    end
    D.AdjustTimeByMinutes = function(date, minutes)
        local t = read(1, date, "AdjustTimeByMinutes")
        minutes = int_arg(2, minutes, "AdjustTimeByMinutes")
        local total = ((t.hour < 0 or t.minute < 0) and 0 or t.hour * 60 + t.minute) + minutes
        local days = trunc(total / 1440)
        if days ~= 0 then
            total = total - days * 1440
            adjust_days(t, days)
        end
        if total < 0 then
            adjust_days(t, -1)
            total = total + 1440
        end
        t.hour, t.minute = floor(total / 60), mod(total, 60)
        return push(t)
    end
    -- 1 when the first is earlier, -1 when it is later; a field either leaves unset is passed over.
    D.CompareCalendarTime = function(lhs, rhs)
        local l, r = read(1, lhs, "CompareCalendarTime"), read(2, rhs, "CompareCalendarTime")
        for _, key in ipairs({ "year", "month", "monthDay", "weekday", "hour", "minute" }) do
            local a, b = l[key], r[key]
            if a >= 0 and b >= 0 and a ~= b then return a < b and 1 or -1 end
        end
        return 0
    end
    -- The PC's offset from UTC now, in seconds.
    local function local_offset()
        local now = time()
        local d = date("*t", now)
        local wall = to_days(d.year, d.month - 1, d.day) * 86400 + d.hour * 3600 + d.min * 60 + d.sec
        return floor((wall - now) / 60 + 0.5) * 60
    end
    -- The epoch in microseconds.
    D.GetCalendarTimeFromEpoch = function(epoch)
        local v = is_number(epoch) and tonumber(epoch) or -1
        if not (v >= 0 and v <= 9007199254740991) then
            arg_error(1, "GetCalendarTimeFromEpoch", USAGE.GetCalendarTimeFromEpoch)
        end
        return push(from_seconds(floor(floor(v) / 1000000) + local_offset()))
    end
    -- The realm's own clock, agreeing with GetGameTime(); nothing before the server sets it.
    D.GetCurrentCalendarTime = function()
        local realm = __classicapi_realm_clock()
        if realm then return push(from_seconds(realm)) end
    end
    D.GetServerTimeLocal = function()
        local realm = __classicapi_realm_clock()
        if realm then return realm end
    end
    D.GetSecondsUntilDailyReset = function()
        local realm, now = __classicapi_realm_clock()
        now = now or realm
        if now then return 86399 - mod(floor(now), 86400) end
    end
end

-- GetTimeCached() (time/Cached.cpp): GetTime() is already one value a frame here.
function GetTimeCached() return GetTime() end

-- ── table/FindIndexedMismatch.cpp ────────────────────────────────────────────────────────────
ns("C_TableUtil").FindIndexedMismatch = function(a, b)
    if type(a) ~= "table" then
        arg_error(1, "FindIndexedMismatch", "table expected, got " .. (a == nil and "no value" or type(a)))
    end
    if type(b) ~= "table" then
        arg_error(2, "FindIndexedMismatch", "table expected, got " .. (b == nil and "no value" or type(b)))
    end
    for i = 1, math.max(__classicapi_border(a), __classicapi_border(b)) do
        if rawget(a, i) ~= rawget(b, i) then return i end
    end
    return nil
end

-- ── group/Info.cpp ───────────────────────────────────────────────────────────────────────────
-- A 1.12 group is always the home one, so the instance category (2) names no group.
LE_PARTY_CATEGORY_HOME, LE_PARTY_CATEGORY_INSTANCE, NUM_LE_PARTY_CATEGORYS = 1, 2, 2
do
    local function home(category) return not (is_number(category) and trunc(tonumber(category)) == 2) end
    function IsInRaid(category) return home(category) and GetNumRaidMembers() > 0 end
    function IsInGroup(category)
        return home(category) and (GetNumRaidMembers() > 0 or GetNumPartyMembers() > 0)
    end
    function GetNumGroupMembers(category)
        if not home(category) then return 0 end
        local raid, party = GetNumRaidMembers(), GetNumPartyMembers()
        if raid > 0 then return raid end
        return party > 0 and party + 1 or 0
    end
end

-- ── cvar/Info.cpp ────────────────────────────────────────────────────────────────────────────
do
    local C = ns("C_CVar")
    -- value, default, isStoredServerAccount, isStoredServerCharacter, isLockedFromUser, isSecure,
    -- isReadOnly; nil for no such CVar.
    C.GetCVarInfo = function(name)
        if not is_string(name) then error('Usage: C_CVar.GetCVarInfo("cvar")', 2) end
        local value, default, read_only = __classicapi_cvar(tostring(name))
        if not value then return nil end
        return value, default, false, __classicapi_cvar_is_character(tostring(name)), false, false, read_only
    end
    C.DoesCVarExist = function(name)
        return is_string(name) and __classicapi_cvar(tostring(name)) ~= nil or false
    end
    C.AreCVarsLoaded = function() return true end
end

-- ── console/Shell.cpp ConsoleAddMessage, chat/SystemMessage.cpp ──────────────────────────────
function SendSystemMessage(message)
    if not is_string(message) then error('Usage: SendSystemMessage("message")', 2) end
    __classicapi_fire("CHAT_MSG_SYSTEM", tostring(message), "", "", "", "", "", 0, 0, "", 0, 0, "")
end

-- ── spell/CastCount.cpp, spell/AutoAttack.cpp, spell/Tabs.cpp ────────────────────────────────
do
    local S, B = ns("C_Spell"), ns("C_SpellBook")
    local function casts(id)
        local r, least = { __classicapi_reagents(id) }, nil
        for i = 1, table.getn(r), 2 do
            if r[i + 1] > 0 then
                local n = floor(GetItemCount(r[i]) / r[i + 1])
                if not least or n < least then least = n end
            end
        end
        return least or 0
    end
    local function pet_bank(bank) return is_number(bank) and trunc(tonumber(bank)) == 1 end
    S.GetSpellCastCount = function(spell) return casts(__classicapi_resolve_spell(spell)) end
    B.GetSpellBookItemCastCount = function(slot, bank)
        return casts(__classicapi_book_spell(slot, pet_bank(bank)))
    end
    B.IsRangedAutoAttackSpellBookItem = function(slot, book)
        local pet = type(book) == "number" and pet_bank(book)
            or type(book) == "string" and string.lower(book) == "pet"
        return S.IsRangedAutoAttackSpell(__classicapi_book_spell(slot, pet))
    end
    B.GetNumSpellBookSkillLines = function() return GetNumSpellTabs() end
    B.GetSpellBookSkillLineInfo = function(index)
        index = is_number(index) and trunc(tonumber(index)) or 0
        if index < 1 or index > GetNumSpellTabs() then return end
        local name, icon, offset, count = GetSpellTabInfo(index)
        return { name = name or "", iconID = icon or "", itemIndexOffset = offset, numSpellBookItems = count,
            isGuild = false, shouldHide = false }
    end
    B.GetSpellBookItemSkillLineIndex = function(slot, bank)
        if not is_number(slot) or pet_bank(bank) then return end
        slot = trunc(tonumber(slot))
        if slot < 1 then return end
        for i = 1, GetNumSpellTabs() do
            local _, _, offset, count = GetSpellTabInfo(i)
            if slot <= offset + count then return i end
        end
    end
end

-- ── quest/Log.cpp, quest/Info.cpp ────────────────────────────────────────────────────────────
do
    local Q = ns("C_QuestLog")
    local id_of = Q.GetQuestIDForLogIndex
    local function find(id)
        id = trunc(tonumber(id))
        if id <= 0 then return end
        for i = 1, GetNumQuestLogEntries() do
            if id_of(i) == id then return i end
        end
    end
    Q.GetLogIndexForQuestID = function(id)
        if not is_number(id) then error("Usage: GetLogIndexForQuestID(questID)", 2) end
        return find(id)
    end
    Q.GetHeaderIndexForQuest = function(id)
        if not is_number(id) then error("Usage: GetHeaderIndexForQuest(questID)", 2) end
        for i = (find(id) or 0) - 1, 1, -1 do
            if (id_of(i) or 0) == 0 then return i end
        end
    end
    local function row(index)
        index = is_number(index) and trunc(tonumber(index)) or 0
        if index >= 1 and index <= GetNumQuestLogEntries() then return index end
    end
    Q.GetInfo = function(index)
        index = row(index)
        if not index then return end
        local title, level, _, header, collapsed = GetQuestLogTitle(index)
        return { title = title or "", questLogIndex = index, questID = id_of(index) or 0, level = level or 0,
            difficultyLevel = level or 0, suggestedGroup = 0, frequency = 0, isHeader = header ~= nil,
            useMinimalHeader = false, sortAsNormalQuest = false, isCollapsed = collapsed ~= nil,
            startEvent = false, isTask = false, isBounty = false, isStory = false, isScaling = false,
            isOnMap = false, hasLocalPOI = false, isHidden = false, isAutoComplete = false,
            overridesSortOrder = false, readyForTranslation = true, isInternalOnly = false,
            isAbandonOnDisable = false, questClassification = 7 }
    end
    Q.GetQuestLogTitle = function(index)
        index = row(index)
        if not index then return end
        local title, level, _, header, collapsed, complete = GetQuestLogTitle(index)
        return title, level, 0, header ~= nil, collapsed ~= nil, complete, 0, id_of(index) or 0,
            false, false, false, false, false, false, false, false, false
    end
    Enum.QuestFrequency = Enum.QuestFrequency or { Default = 0, Daily = 1, Weekly = 2, ResetByScheduler = 3 }
    Enum.QuestClassification = Enum.QuestClassification or { Important = 0, Legendary = 1, Campaign = 2,
        Calling = 3, Meta = 4, Recurring = 5, Questline = 6, Normal = 7, BonusObjective = 8, Threat = 9,
        WorldQuest = 10 }
end
