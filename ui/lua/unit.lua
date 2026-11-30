-- Later clients' unit helpers, over 1.12's UnitClass and UnitRace.

local CLASS_IDS = {
    WARRIOR = 1, PALADIN = 2, HUNTER = 3, ROGUE = 4, PRIEST = 5,
    SHAMAN = 7, MAGE = 8, WARLOCK = 9, DRUID = 11,
}

-- UnitClassBase(unit) -> classFile, classID
function UnitClassBase(unit)
    local _, file = UnitClass(unit)
    if not file then return nil end
    return file, CLASS_IDS[file]
end

-- UnitRaceBase(unit) -> raceFile, raceID, as 1.12's UnitRace's second return names it.
local RACE_IDS = {
    Human = 1, Orc = 2, Dwarf = 3, NightElf = 4, Scourge = 5, Tauren = 6, Gnome = 7, Troll = 8,
    Goblin = 9, BloodElf = 10, HighElf = 10,
}
function UnitRaceBase(unit)
    local _, file = UnitRace(unit)
    if not file then return nil end
    return file, RACE_IDS[file]
end
