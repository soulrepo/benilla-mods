-- nampower's spellbook helpers, over 1.12's GetSpellName and the mod's (name, rank) -> id map.

local function book_rows()
    local rows, i = {}, 1
    while true do
        local name, rank = GetSpellName(i, "spell")
        if not name then break end
        rows[i] = { name = name, rank = rank or "" }
        i = i + 1
    end
    return rows
end

-- GetSpellIdForName(name) -> the highest rank's spell id in your book, 0 when absent.
function GetSpellIdForName(name)
    if type(name) ~= "string" then error("Usage: GetSpellIdForName(spellName)", 2) end
    local lname, best = string.lower(name), 0
    local rows = book_rows()
    for i = 1, table.getn(rows) do
        local r = rows[i]
        if string.lower(r.name) == lname then
            best = __nampower_id(r.name, r.rank) or best
        end
    end
    return best
end

-- GetSpellSlotTypeIdForName(name) -> slot, bookType, spellId for the highest rank, or 0s.
function GetSpellSlotTypeIdForName(name)
    if type(name) ~= "string" then error("Usage: GetSpellSlotTypeIdForName(spellName)", 2) end
    local lname, slot, id = string.lower(name), 0, 0
    local rows = book_rows()
    for i = 1, table.getn(rows) do
        local r = rows[i]
        if string.lower(r.name) == lname then
            slot = i
            id = __nampower_id(r.name, r.rank) or 0
        end
    end
    if slot == 0 then return 0, "unknown", 0 end
    return slot, "spell", id
end

-- GetUnitGUID(unit): nampower's spelling of the unit's guid, "0x" and 16 hex digits.
function GetUnitGUID(unit)
    local _, guid = UnitExists(unit)
    return guid
end
