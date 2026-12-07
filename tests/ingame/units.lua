-- ClassicAPI's unit, creature, container and aura functions (unit/*.cpp, creature/Info.cpp,
-- container/ID.cpp, aura/*.cpp).

local function count(...) return arg.n end
local HEARTHSTONE = 6948

test("UnitGUID, UnitTokenFromGUID, UnitClassBase, UnitRaceBase", { function()
    ClearTarget()
    local g = UnitGUID("player")
    check("UnitGUID is 0x and 16 upper-case hex digits", type(g) == "string" and string.find(g, "^0x[0-9A-F]+$")
        and string.len(g) == 18, g)
    check_eq("the guid SuperWoW gives", g, (select(2, UnitExists("player"))))
    check_eq("UnitGUID of nobody", UnitGUID("target"), nil)
    check_eq("UnitTokenFromGUID", UnitTokenFromGUID(g), "player")
    check_eq("UnitClassBase", UnitClassBase("player"), "MAGE")
    check_eq("UnitClassBase's id", select(2, UnitClassBase("player")), 8)
    check_eq("UnitRaceBase", UnitRaceBase("player"), "Human")
    check_eq("UnitRaceBase's id", select(2, UnitRaceBase("player")), 1)
    check_eq("UnitClassBase of nobody: two nils", count(UnitClassBase("target")), 2)
    check_eq("UnitClassBase of nobody", UnitClassBase("target"), nil)
end })

test("C_CreatureInfo: class and race info", { function()
    local c = C_CreatureInfo.GetClassInfo(8)
    check("GetClassInfo(8)", type(c) == "table" and c.className == "Mage" and c.classFile == "MAGE" and c.classID == 8, c)
    check_eq("GetClassInfo of no class", C_CreatureInfo.GetClassInfo(99), nil)
    local r = C_CreatureInfo.GetRaceInfo(1)
    check("GetRaceInfo(1)", type(r) == "table" and r.raceName == "Human" and r.clientFileString == "Human"
        and r.raceID == 1, r)
    check_eq("GetRaceInfo of no race", C_CreatureInfo.GetRaceInfo(99), nil)
end })

test("C_Container.GetContainerItemID", { function()
    local found
    for slot = 1, GetContainerNumSlots(0) do
        if C_Container.GetContainerItemID(0, slot) == HEARTHSTONE then found = slot end
    end
    check("the Hearthstone in the backpack", found ~= nil)
    local empty
    for slot = 1, GetContainerNumSlots(0) do
        if not GetContainerItemLink(0, slot) then empty = slot end
    end
    if empty then
        check_eq("an empty slot answers nothing", count(C_Container.GetContainerItemID(0, empty)), 0)
    end
end })

-- Arcane Intellect on me, cast fresh. The port's aura readers are not upstream's yet (aura/Data.cpp,
-- Source.cpp: the exact duration, the caster cache, UnitAura's 16 values): those are reported, not
-- checked.
test("C_UnitAuras: an aura's table and its positional values", {
    refresh(), gm_at("player", ".unaura 10157"),
    function() CastSpellByName("Arcane Intellect", 1) return 1 end,
    function()
        local index, data
        for i = 1, 32 do
            local d = C_UnitAuras.GetAuraDataByIndex("player", i, "HELPFUL")
            if d and d.spellId == 10157 then index, data = i, d end
        end
        need("GetAuraDataByIndex finds Arcane Intellect", data ~= nil)
        check_eq("name", data.name, "Arcane Intellect")
        check_eq("isHelpful", data.isHelpful, true)
        check_eq("isHarmful", data.isHarmful, false)
        check("expirationTime about 30 min ahead", math.abs(data.expirationTime - GetTime() - 1800) < 5,
            data.expirationTime - GetTime())
        check("icon", type(data.icon) == "string", data.icon)
        check_eq("timeMod", data.timeMod, 1)
        local name, _, _, _, dur, _, src, _, _, id = C_UnitAuras.UnitAura("player", index, "HELPFUL")
        check("UnitAura: name and spellId", name == "Arcane Intellect" and id == 10157, { name, id })
        check_eq("an index past the auras", C_UnitAuras.GetAuraDataByIndex("player", 40, "HELPFUL"), nil)
        info("not ported yet: duration", data.duration, "(upstream 1800), sourceUnit", data.sourceUnit,
            "(upstream player), UnitAura values", count(C_UnitAuras.UnitAura("player", index, "HELPFUL")),
            "(upstream 16), GetPlayerAuraBySpellID", type(C_UnitAuras.GetPlayerAuraBySpellID))
    end,
})
