-- ClassicAPI's plain globals (docs/API.md) that the addons in use call: the player's state, the
-- modifier keys by side, spell links and casts by id, unit tokens by guid, the clipboard.

local B = bit.band
local function state() return __classicapi_player_state() end

-- No secure-frame system here, so nothing is ever locked down.
InCombatLockdown = InCombatLockdown or function() return false end

IsSwimming = IsSwimming or function() local f = state(); return B(f, 0x200000) ~= 0 end
IsFalling = IsFalling or function() local f = state(); return B(f, 0x6000) ~= 0 end
IsFlying = IsFlying or function() return false end
IsIndoors = IsIndoors or function() local _, _, out = state(); return not out end
IsOutdoors = IsOutdoors or function() local _, _, out = state(); return out and true or false end
IsStealthed = IsStealthed or function()
    local _, _, _, stealthed, mounted = state()
    return stealthed and not mounted and true or false
end
GetShapeshiftFormID = GetShapeshiftFormID or function()
    local _, form = state()
    return form or 0
end
GetUnitSpeed = GetUnitSpeed or function(unit)
    local current, run, swim = __classicapi_unit_speed(unit or "player")
    return current or 0, run or 0, 0, swim or 0
end

local function key(bit) return function() return B(__classicapi_keys(), bit) ~= 0 end end
IsLeftShiftKeyDown = IsLeftShiftKeyDown or key(1)
IsRightShiftKeyDown = IsRightShiftKeyDown or key(2)
IsLeftControlKeyDown = IsLeftControlKeyDown or key(4)
IsRightControlKeyDown = IsRightControlKeyDown or key(8)
IsLeftAltKeyDown = IsLeftAltKeyDown or key(16)
IsRightAltKeyDown = IsRightAltKeyDown or key(32)

-- UnitInRange(unit): a group unit within 40 yards; anything else (false, false).
local function is_group_unit(unit)
    if type(unit) ~= "string" or not UnitExists(unit) then return false end
    local inGroup = (GetNumPartyMembers and GetNumPartyMembers() or 0) > 0
        or (GetNumRaidMembers and GetNumRaidMembers() or 0) > 0
    if not inGroup then return false end
    if UnitIsUnit(unit, "player") or UnitIsUnit(unit, "pet") then return true end
    if UnitInParty(unit) or UnitInRaid(unit) then return true end
    for i = 1, 4 do if UnitIsUnit(unit, "partypet" .. i) then return true end end
    for i = 1, GetNumRaidMembers and GetNumRaidMembers() or 0 do
        if UnitIsUnit(unit, "raidpet" .. i) then return true end
    end
    return false
end
UnitInRange = UnitInRange or function(unit)
    if not is_group_unit(unit) then return false, false end
    if UnitIsUnit(unit, "player") then return true, true end
    local d = __unitxp_distance and __unitxp_distance("player", unit, "Gaussian")
    if not d then return false, true end
    return d <= 40, true
end

-- CopyToClipboard(text [, removeMarkup]) -> bytes copied.
local function strip(s)
    s = string.gsub(s, "||", "\001")
    s = string.gsub(s, "|c%x%x%x%x%x%x%x%x", "")
    s = string.gsub(s, "|r", "")
    s = string.gsub(s, "|H.-|h(.-)|h", "%1")
    s = string.gsub(s, "|T.-|t", "")
    s = string.gsub(s, "|A.-|a", "")
    s = string.gsub(s, "|n", "\n")
    s = string.gsub(s, "\001", "|")
    return s
end
CopyToClipboard = CopyToClipboard or function(text, removeMarkup)
    if text == nil then return 0 end
    text = tostring(text)
    if removeMarkup then text = strip(text) end
    __classicapi_clipboard(text)
    return string.len(text)
end

-- UnitTokenFromGUID(guid): the first token that names the guid.
local function tokens()
    local list = { "player", "pet" }
    for i = 1, 4 do table.insert(list, "party" .. i) end
    for i = 1, 4 do table.insert(list, "partypet" .. i) end
    for i = 1, 40 do table.insert(list, "raid" .. i) end
    for i = 1, 40 do table.insert(list, "raidpet" .. i) end
    for _, t in ipairs({ "target", "focus", "npc", "mouseover", "softenemy", "softfriend", "softinteract" }) do
        table.insert(list, t)
    end
    return list
end
local TOKENS = tokens()
UnitTokenFromGUID = UnitTokenFromGUID or function(guid)
    if type(guid) ~= "string" then return nil end
    local want = string.upper(guid)
    for _, t in ipairs(TOKENS) do
        local g = UnitGUID(t)
        if g and string.upper(g) == want then return t end
    end
    return nil
end

-- GetSpellLink(spellID) / GetSpellLink(slot, bookType) -> link, spellID
GetSpellLink = GetSpellLink or function(a, book)
    local id
    if book then
        local name, rank = GetSpellName(a, book)
        if not name then return nil end
        local full = (rank and rank ~= "") and (name .. "(" .. rank .. ")") or name
        id = select(7, GetSpellInfo(full)) or select(7, GetSpellInfo(name))
        if not id then return nil end
    else
        id = tonumber(a)
        if not id then
            id = select(7, GetSpellInfo(a))
            if not id then return nil end
        end
    end
    local name = GetSpellInfo(id)
    if not name then return nil end
    return "|cff71d5ff|Hspell:" .. id .. ":0|h[" .. name .. "]|h|r", id
end

-- CastSpellByID(spellID [, target]): by name and rank; a unit target through SuperWoW's
-- CastSpellByName(spell, unit), "player" as a self cast.
CastSpellByID = CastSpellByID or function(id, target)
    id = tonumber(id)
    local name, rank = SpellInfo and SpellInfo(id)
    if not name then name = GetSpellInfo(id) end
    if not name then return end
    local spell = (rank and rank ~= "") and (name .. "(" .. rank .. ")") or name
    if target == "player" then
        CastSpellByName(spell, 1)
    elseif target and target ~= "cursor" then
        CastSpellByName(spell, target)
    else
        CastSpellByName(spell)
    end
end
