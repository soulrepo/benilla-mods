-- ClassicAPI's spell functions as spell/Info.cpp answers them.

local function count(...) return arg.n end
local FB1, FB11 = 116, 25304 -- Frostbolt rank 1, and rank 11, the book's highest

-- The caster's cost: 25 mana, less Frost Channeling's 5% a rank when the rig has it.
local function talent_rank(name)
    for tab = 1, GetNumTalentTabs() do
        for i = 1, GetNumTalents(tab) do
            local n, _, _, _, rank = GetTalentInfo(tab, i)
            if n == name then return rank end
        end
    end
    return 0
end
local function fb1_cost() return math.floor(25 * (1 - 0.05 * talent_rank("Frost Channeling")) + 0.5) end

test("GetSpellInfo: ten values", { function()
    local name, rank, icon, cost, funnel, power, cast, min, max, id = GetSpellInfo(FB1)
    check_eq("ten values", count(GetSpellInfo(FB1)), 10)
    check_eq("name", name, "Frostbolt")
    check_eq("rank", rank, "Rank 1")
    check("icon is a path", type(icon) == "string" and string.find(string.lower(icon), "interface") ~= nil, icon)
    check_eq("cost, the caster's", cost, fb1_cost())
    check_eq("isFunnel", funnel, false)
    check_eq("powerType mana", power, 0)
    -- The caster's effective cast time: 1.5 s less Improved Frostbolt's 0.5.
    check_eq("castTime in ms", cast, 1000)
    check("range from 0", min == 0 and type(max) == "number" and max >= 30, { min, max })
    check_eq("spellID", id, FB1)
end })

test("GetSpellInfo by name, by book slot, and of nothing", { function()
    local id = select(10, GetSpellInfo("Frostbolt"))
    check_eq("a name is its highest known rank", id, FB11)
    local slot = FindSpellBookSlotByID(FB11)
    check("FindSpellBookSlotByID", type(slot) == "number", { FindSpellBookSlotByID(FB11) })
    check_eq("FindSpellBookSlotByID's book", select(2, FindSpellBookSlotByID(FB11)), "spell")
    check_eq("GetSpellInfo(slot, book)", select(10, GetSpellInfo(slot, "spell")), FB11)
    check_eq("FindSpellBookSlotByID of a spell not known", FindSpellBookSlotByID(FB1 + 999990), nil)
    check_eq("an unknown id answers nothing", count(GetSpellInfo(999999)), 0)
end })

test("C_Spell: info table, name, texture, link", { function()
    local t = C_Spell.GetSpellInfo(FB1)
    need("C_Spell.GetSpellInfo is a table", type(t) == "table")
    check_eq("name", t.name, "Frostbolt")
    check_eq("rank", t.rank, "Rank 1")
    check_eq("spellID", t.spellID, FB1)
    check_eq("castTime", t.castTime, 1000)
    check_eq("cost, the caster's", t.cost, fb1_cost())
    check_eq("isFunnel", t.isFunnel, false)
    check("iconID and originalIconID are paths", type(t.iconID) == "string" and type(t.originalIconID) == "string",
        { t.iconID, t.originalIconID })
    check_eq("C_Spell.GetSpellInfo of nothing", C_Spell.GetSpellInfo(999999), nil)
    check_eq("C_Spell.GetSpellName", C_Spell.GetSpellName(FB1), "Frostbolt")
    check_eq("C_Spell.GetSpellName of nothing", C_Spell.GetSpellName(999999), nil)
    check_eq("C_Spell.GetSpellTexture gives two", count(C_Spell.GetSpellTexture(FB1)), 2)
    local link = "|cff71d5ff|Hspell:116:0|h[Frostbolt]|h|r"
    check_eq("GetSpellLink", GetSpellLink(FB1), link)
    check_eq("GetSpellLink's id", select(2, GetSpellLink(FB1)), FB1)
    check_eq("C_Spell.GetSpellLink gives one", count(C_Spell.GetSpellLink(FB1)), 1)
    check_eq("C_Spell.GetSpellLink", C_Spell.GetSpellLink(FB1), link)
end })
