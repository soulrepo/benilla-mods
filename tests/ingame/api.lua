-- SuperWoW's functions and hooked stock functions, each in the shape the DLL answers.

local GUID = "^0x%x%x%x%x%x%x%x%x%x%x%x%x%x%x%x%x$"

test("detection globals", { function()
    check("SUPERWOW_VERSION is a version string", type(SUPERWOW_VERSION) == "string" and tonumber(SUPERWOW_VERSION) ~= nil,
        SUPERWOW_VERSION)
    check("SUPERWOW_STRING", type(SUPERWOW_STRING) == "string", SUPERWOW_STRING)
end })

test("UnitExists answers the guid", { function()
    ClearTarget()
    local e, g = UnitExists("player")
    check_eq("UnitExists(player)", e, 1)
    check("its guid is 0x and 16 hex digits", type(g) == "string" and string.find(g, GUID) ~= nil, g)
    check("a guid is a unit token", UnitName(g) == UnitName("player"), UnitName(g))
    check_eq("UnitExists of nothing", (UnitExists("target")), nil)
end })

test("SpellInfo", { function()
    local name, rank, tex, min, max = SpellInfo(116)
    check_eq("name", name, "Frostbolt")
    check_eq("rank", rank, "Rank 1")
    check("texture", type(tex) == "string" and string.find(string.lower(tex), "interface") ~= nil, tex)
    check("range 0-30", min == 0 and max == 30, { min, max })
    check_eq("a spell not in my book", (SpellInfo(25304)), "Frostbolt")
    check_eq("an unknown id", (SpellInfo(999999)), nil)
end })

test("GetSpellName answers the spell id", { function()
    local found
    for i = 1, 200 do
        local name, rank, id = GetSpellName(i, "spell")
        if not name then break end
        if name == "Frostbolt" and rank == "Rank 1" then found = id end
    end
    check_eq("Frostbolt(Rank 1)'s id", found, 116)
    check("past the book: three nils", GetSpellName(999, "spell") == nil)
end })

test("UnitMana has no second value for a mage", { function()
    local mana, druid = UnitMana("player")
    check("UnitMana", type(mana) == "number" and druid == nil, { mana, druid })
end })

test("GetSpeed", { function()
    local run, swim = GetSpeed()
    check("run 7 yd/s", run and math.abs(run - 7) < 0.01, run)
    check("swim 4.72 yd/s", swim and math.abs(swim - 4.722) < 0.01, swim)
end })

test("weapon enchants and actions", { function()
    local mh, oh = GetWeaponEnchantID()
    check("no temporary enchants", mh == nil and oh == nil, { mh, oh })
    check_eq("GetWeaponEnchantID of a non-player", (GetWeaponEnchantID("target")), nil)
    -- An empty action slot is three nils; a filled one names its kind.
    local empty, filled
    for slot = 1, 120 do
        if HasAction(slot) then filled = filled or slot else empty = empty or slot end
    end
    if empty then
        local a, b, c = GetActionText(empty)
        check("an empty slot", a == nil and b == nil and c == nil, { a, b, c })
    end
    if filled then
        local _, kind, id = GetActionText(filled)
        check("a filled slot's kind and id", (kind == "SPELL" or kind == "ITEM" or kind == "MACRO") and type(id) == "number",
            { kind, id })
    end
end })

test("maps", { function()
    local l, r, t, b = GetMapBoundaries(1, 0)
    check("Kalimdor's rect", type(l) == "number" and type(r) == "number" and type(t) == "number" and type(b) == "number",
        { l, r, t, b })
    local x, y, z = GetMapPositionWorldLoc(1, 0, 0.5, 0.5)
    check("a world point under Kalimdor's middle", type(x) == "number" and type(y) == "number" and type(z) == "number",
        { x, y, z })
    check_eq("a map index that names no map", (GetMapBoundaries(99, 0)), nil)
    check("GetMapBoundaries wants numbers", not pcall(GetMapBoundaries, "a", 0))
    -- Headless there is no cursor over the world: nil, but no error.
    check("CursorPosition answers", pcall(CursorPosition))
end })

test("switches: Clickthrough and SetAutoloot", { function()
    check_eq("Clickthrough() off at load", Clickthrough(), 0)
    check_eq("Clickthrough(1)", Clickthrough(1), 1)
    check_eq("Clickthrough() now", Clickthrough(), 1)
    check_eq("Clickthrough(nil) turns it off", Clickthrough(nil), 0)
    check_eq("SetAutoloot() off at load", SetAutoloot(), 0)
    check_eq("SetAutoloot(1)", SetAutoloot(1), 1)
    check_eq("SetAutoloot(nil)", SetAutoloot(nil), 0)
end })

test("files: ExportFile and ImportFile", { function()
    ExportFile("superwow_ingame_test", "hello there")
    local text = ImportFile("superwow_ingame_test")
    check("ImportFile reads what ExportFile wrote", type(text) == "string" and string.find(text, "hello there", 1, true) ~= nil,
        text)
    check_eq("ImportFile of no file", ImportFile("superwow_no_such_file"), nil)
    check_eq("CombatLogAdd answers 1", CombatLogAdd("superwow in-game test"), 1)
    check_eq("CombatLogAdd to the raw log", CombatLogAdd("superwow in-game test", 1), 1)
end })

test("quests with an empty log", { function()
    check_eq("GetQuestIDForLogIndex(1)", GetQuestIDForLogIndex(1), nil)
    check_eq("GetQuestLinkForLogIndex(1)", GetQuestLinkForLogIndex(1), nil)
end })

test("sound drivers", { function()
    local n, current = GetSoundDevices()
    check("GetSoundDevices: a count and the driver in use", type(n) == "number" and type(current) == "number", { n, current })
    check_eq("GetNumSoundDrivers", GetNumSoundDrivers(), n)
    check_eq("GetLoadedSoundDriver", GetLoadedSoundDriver(), current)
    check_eq("GetSoundDriverName past the end", GetSoundDriverName(n + 5), nil)
end })

test("CVars, at the DLL's defaults", { function()
    local defaults = { FoV = "1.57079", NameplateRange = "20", NameplateMotion = "1", ChatBubbleRange = "60",
        ChatBubblesRaid = "1", ChatBubblesBattleground = "1", ChatBubblesWhisper = "1", ChatBubblesCreatures = "1",
        BackgroundSound = "0", UncapSounds = "0", InterfaceVolume = "1.0", LootSparkle = "1", HealingText = "1",
        SelectionCircleStyle = "1" }
    for name, value in pairs(defaults) do
        local v = GetCVar(name)
        check(name .. " is registered", v ~= nil)
        if v ~= nil and v ~= value then info(name, "=", v, "(saved; default " .. value .. ")") end
    end
    SetCVar("HealingText", "0")
    check_eq("SetCVar takes", GetCVar("HealingText"), "0")
    SetCVar("HealingText", "1")
end })
