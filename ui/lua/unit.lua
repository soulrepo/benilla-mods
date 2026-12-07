-- Later clients' unit helpers, over 1.12's UnitClass and UnitRace.

local CLASS_IDS = {
    WARRIOR = 1, PALADIN = 2, HUNTER = 3, ROGUE = 4, PRIEST = 5,
    SHAMAN = 7, MAGE = 8, WARLOCK = 9, DRUID = 11,
}

-- UnitClassBase(unit) -> classFile, classID
-- A non-string unit raises; an unknown class is two nils.
function UnitClassBase(unit)
    if type(unit) ~= "string" and type(unit) ~= "number" then error("Usage: UnitClassBase(\"unit\")", 2) end
    local _, file = UnitClass(unit)
    local id = file and CLASS_IDS[file]
    if not id then return nil, nil end
    return file, id
end

-- UnitRaceBase(unit) -> raceFile, raceID, as 1.12's UnitRace's second return names it.
local RACE_IDS = {
    Human = 1, Orc = 2, Dwarf = 3, NightElf = 4, Scourge = 5, Tauren = 6, Gnome = 7, Troll = 8,
    Goblin = 9, BloodElf = 10, HighElf = 10,
}
function UnitRaceBase(unit)
    if type(unit) ~= "string" and type(unit) ~= "number" then error("Usage: UnitRaceBase(\"unit\")", 2) end
    local _, file = UnitRace(unit)
    local id = file and RACE_IDS[file]
    if not id then return nil, nil end
    return file, id
end
