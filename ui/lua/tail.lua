-- The last of ClassicAPI's plain functions, over ui/tail.rs.

local function ns(name)
    local t = getglobal(name)
    if type(t) ~= "table" then t = {}; setglobal(name, t) end
    return t
end
local floor = math.floor
local function whole(v)
    v = tonumber(v)
    if not v then return nil end
    return v < 0 and math.ceil(v) or floor(v)
end
local function flag_set(mask, bit) return math.mod(floor(mask / bit), 2) == 1 end

-- Spells ------------------------------------------------------------------------------------

local S, B, A = ns("C_Spell"), ns("C_SpellBook"), ns("C_ActionBar")
local function known(spell) return (__classicapi_spell_text(spell)) end
local function in_pet_book(id)
    if not FindSpellBookSlotBySpellID then return false end
    local ok, _, book = pcall(FindSpellBookSlotBySpellID, id)
    return ok and book == "pet"
end

-- C_Spell.GetSpellCooldown(spell[, buf]) (spell/Cooldown.cpp).
function S.GetSpellCooldown(spell, buf)
    local id = known(spell)
    if not id then return end
    local start, duration, enabled, gcd = __classicapi_spell_cooldown(id, in_pet_book(id))
    local t = type(buf) == "table" and buf or {}
    t.startTime, t.duration, t.isEnabled = start, duration, enabled
    t.isActive = enabled and start ~= 0 and duration ~= 0
    t.modRate, t.isOnGCD = 1, gcd
    return t
end

-- C_Spell.IsSpellInRange(spell[, unit]) (spell/InRange.cpp): nil where range says nothing.
function S.IsSpellInRange(spell, unit)
    local id = known(spell)
    if not id or type(unit) ~= "string" then return nil end
    return __classicapi_cast_range(id, unit, in_pet_book(id))
end

function B.GetCurrentLevelSpells(level)
    return __classicapi_level_spells(math.max(0, whole(level) or 0))
end
function B.GetSkillLineIndexByID(line)
    line = whole(line)
    if not line or line <= 0 then return end
    local want = __classicapi_skill_line(line)
    if not want then return end
    for i = 1, GetNumSpellTabs() do
        if GetSpellTabInfo(i) == want then return i end
    end
end
function B.ContainsAnyDisenchantSpell() return __classicapi_knows_disenchant() end

-- C_ActionBar.GetPetActionInfo(index) (pet/ActionBar.cpp).
local function pet_guid() return UnitExists("pet") end
function A.GetPetActionInfo(index)
    index = whole(index)
    if not index then error("Usage: C_ActionBar.GetPetActionInfo(index)", 2) end
    if not pet_guid() or index < 1 then return end
    local name, texture, token, active, allowed, enabled, spell = __classicapi_pet_slot(index)
    if not name then return end
    local range
    if spell and UnitExists("target") then range = __classicapi_cast_range(spell, "target", true) end
    return name, texture, token and 1 or nil, active, allowed, enabled, spell, range ~= nil, range == true
end
function GetPetActionSlotUsable(index)
    index = whole(index)
    if not index then error("Usage: GetPetActionSlotsUsable(index)", 2) end
    if not pet_guid() or index < 1 or index > 18 then return true end
    local _, _, _, _, _, _, spell = __classicapi_pet_slot(index)
    if spell then return (__classicapi_pet_usable(spell)) end
    return GetPetActionsUsable() and true or false
end

-- Items and objects -------------------------------------------------------------------------

local I = ns("C_Item")
function I.GetItemDataByID(item)
    local id = item
    if type(item) == "string" then
        local _, _, n = string.find(item, "item:(%d+)")
        id = n or item
        if not tonumber(id) then
            local _, link = GetItemInfo(item)
            _, _, id = string.find(link or "", "item:(%d+)")
        end
    end
    id = whole(id)
    if not id or id <= 0 then return nil end
    local t = __classicapi_item_data(id)
    if not t then return nil end
    t.itemID = id
    t.isConjured, t.isOpenable = flag_set(t.flags, 2), flag_set(t.flags, 4)
    t.isLootable, t.isWrapper = flag_set(t.flags, 16), flag_set(t.flags, 512)
    return t
end
function I.GetItemData(location)
    if type(location) ~= "table" and type(location) ~= "string" then
        error("Usage: C_Item.GetItemData(itemLocation)", 2)
    end
    local id = I.GetItemID(location)
    return id and I.GetItemDataByID(id) or nil
end

local O = ns("C_GameObjectInfo")
function O.GetGameObjectInfoByID(id)
    id = whole(id)
    if not id or id <= 0 then return nil end
    local name, kind, display = __classicapi_object_record(id)
    if not name then return nil end
    return { gameObjectID = id, name = name, type = kind, displayID = display }
end

-- Quests, gossip ----------------------------------------------------------------------------

ns("C_QuestLog").IsUnitOnQuest = function(unit, quest)
    quest = whole(quest)
    if type(unit) ~= "string" or not quest or quest <= 0 then return false end
    return __classicapi_unit_on_quest(unit, quest)
end

local G = ns("C_GossipInfo")
-- The marker's place on a map of its continent, in shares of the map.
local function poi_on(map)
    local name, icon, x, y, id, flags = __classicapi_poi()
    if not name then return end
    local left, right, top, bottom, mapID = __classicapi_map_rect(map)
    if not left or mapID ~= id then return end
    return name, icon, (left - y) / (left - right), (top - x) / (top - bottom), flags
end
function G.GetPoiForUiMapID(map)
    if not tonumber(map) then error("Usage: local gossipPoiID = C_GossipInfo.GetPoiForUiMapID(uiMapID)", 2) end
    return poi_on(whole(map)) and 1 or nil
end
function G.GetPoiInfo(map, poi)
    if not tonumber(map) or not tonumber(poi) then
        error("Usage: local gossipPoiInfo = C_GossipInfo.GetPoiInfo(uiMapID, gossipPoiID)", 2)
    end
    if whole(poi) ~= 1 then return nil end
    local name, icon, x, y, flags = poi_on(whole(map))
    if not name or x < 0 or x > 1 or y < 0 or y > 1 then return nil end
    return { name = name, textureIndex = icon, position = CreateVector2D(x, y), inBattleMap = flag_set(flags, 512) }
end
