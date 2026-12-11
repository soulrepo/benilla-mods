-- More of ClassicAPI's globals (docs/API.md) that the addons in use call, over 1.12's calls.
-- Where ClassicAPI reads engine state benilla's nampower and UnitXP mods also publish
-- (unit fields, distances), those are used when present.

local B = bit.band

local function item_id_of(link)
    if type(link) == "number" then return link end
    if type(link) ~= "string" then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id) or tonumber(link)
end

-- ── Spells ───────────────────────────────────────────────────────────────────────────────
function CancelShapeshiftForm()
    local i = GetShapeshiftForm and GetShapeshiftForm() or 0
    if i and i > 0 then CastShapeshiftForm(i) end
end

local function book_find(pred)
    local i = 1
    while true do
        local name, rank = GetSpellName(i, "spell")
        if not name then return nil end
        if pred(name, rank or "", i) then return i, name, rank end
        i = i + 1
    end
end

local function spell_id_of_slot(slot, book)
    return (select(10, GetSpellInfo(slot, book or "spell")))
end

function CanDualWield()
    return book_find(function(name) return name == (GetSpellInfo(674) or "Dual Wield") end) ~= nil
end

function GetSpellSchool(id)
    return C_Spell and C_Spell.GetSpellSchool and C_Spell.GetSpellSchool(id) or nil
end

function GetSpellBaseCooldown(id)
    local ms = GetSpellRecField and GetSpellRecField(id, "recoveryTime") or 0
    local cat = GetSpellRecField and GetSpellRecField(id, "categoryRecoveryTime") or 0
    return math.max(ms or 0, cat or 0), 0
end

-- IsAutoRepeatSpell(name): an auto-repeat spell (Shoot, Auto Shot) running now, read off the
-- action bar slot that holds it.
function IsAutoRepeatSpell(spell)
    local icon = select(3, GetSpellInfo(spell))
    icon = icon and string.lower(icon)
    for slot = 1, 120 do
        if IsAutoRepeatAction(slot) then
            local tex = GetActionTexture(slot)
            if tex and icon and string.lower(tex) == icon then return 1 end
        end
    end
    return nil
end

-- CastSpellNoToggle(spell[, unit]): no cast when the spell is a running auto-repeat or the
-- player already has its aura (a form, stance, aspect or seal).
function CastSpellNoToggle(spell, unit)
    local name = type(spell) == "number" and GetSpellInfo(spell) or spell
    if not name then return end
    local base = string.gsub(name, "%(.-%)$", "")
    if IsAutoRepeatSpell(base) then return end
    local i = 0
    while true do
        local idx = GetPlayerBuff(i, "HELPFUL")
        if idx < 0 then break end
        local id = GetPlayerBuffID and GetPlayerBuffID(idx)
        local aura = id and GetSpellInfo(id)
        if aura == base then return end
        i = i + 1
    end
    for f = 1, GetNumShapeshiftForms and GetNumShapeshiftForms() or 0 do
        local _, fname, active = GetShapeshiftFormInfo(f)
        if active and fname == base then return end
    end
    if type(spell) == "number" then return CastSpellByID(spell, unit) end
    return CastSpellByName(spell, unit)
end

C_Spell = C_Spell or {}
C_Spell.IsAutoAttackSpell = C_Spell.IsAutoAttackSpell or function(id) return tonumber(id) == 6603 end
C_SpellBook = C_SpellBook or {}
C_SpellBook.IsAutoAttackSpellBookItem = C_SpellBook.IsAutoAttackSpellBookItem or function(slot, book)
    return spell_id_of_slot(slot, book) == 6603
end
C_Spell.IsSpellHarmful = C_Spell.IsSpellHarmful or function(spell)
    local id = tonumber(spell) or select(10, GetSpellInfo(spell))
    if not id or not __nampower_spell then return false end
    local t = { select(11, __nampower_spell(id)) }
    for _, x in ipairs(t) do if x == 6 then return true end end
    return false
end
C_Spell.IsSpellReactiveReady = C_Spell.IsSpellReactiveReady or function(spell)
    if not IsSpellUsable then return false end
    return IsSpellUsable(spell) == 1
end
C_Spell.GetSpellMechanicByID = C_Spell.GetSpellMechanicByID or function(id)
    return GetSpellRecField and GetSpellRecField(id, "mechanic") or 0
end

-- ── Items ────────────────────────────────────────────────────────────────────────────────
function GetItemIcon(item)
    local id = item_id_of(item)
    if not id then return nil end
    return (select(9, GetItemInfo(id)))
end

local function find_item(id)
    for slot = 1, 19 do
        if item_id_of(GetInventoryItemLink("player", slot)) == id then return nil, slot end
    end
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            if item_id_of(GetContainerItemLink(bag, slot)) == id then return bag, slot end
        end
    end
    return false
end

function GetItemCooldown(item)
    local id = item_id_of(item)
    if not id then return 0, 0, 0 end
    local bag, slot = find_item(id)
    if bag == false then return 0, 0, 0 end
    if bag == nil then return GetInventoryItemCooldown("player", slot) end
    return GetContainerItemCooldown(bag, slot)
end
C_Container = C_Container or {}
C_Container.GetItemCooldown = C_Container.GetItemCooldown or GetItemCooldown

local function find_by_name(name)
    local lname = string.lower(name or "")
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            local link = GetContainerItemLink(bag, slot)
            local _, _, n = string.find(link or "", "%[(.-)%]")
            if n and string.lower(n) == lname then return bag, slot end
        end
    end
end

C_Item = C_Item or {}
C_Item.EquipItemByName = C_Item.EquipItemByName or function(item, slot)
    local bag, s
    if type(item) == "number" then bag, s = find_item(item) else bag, s = find_by_name(item) end
    if not bag and bag ~= 0 then return end
    PickupContainerItem(bag, s)
    if slot then PickupInventoryItem(slot) else AutoEquipCursorItem() end
end
EquipItemByName = EquipItemByName or C_Item.EquipItemByName
C_Item.UseItemByName = C_Item.UseItemByName or function(item, target)
    if UseItemIdOrName then return UseItemIdOrName(item, target) end
    local bag, s = find_by_name(item)
    if bag then UseContainerItem(bag, s) end
end
C_Item.GetWeaponEnchantInfo = C_Item.GetWeaponEnchantInfo or GetWeaponEnchantInfo

-- C_Item.UseAtCursor(item) (item/UseAtCursor.cpp): the item used, its ground reticle placed under
-- the cursor as C_Spell.CastAtCursor's is. `item` is a location ({bagID, slotIndex} or
-- {equipmentSlotIndex}) or an itemID, link or carried item's name. False for nothing to use.
C_Item.UseAtCursor = function(item)
    local bag, slot, inv
    if type(item) == "table" then
        if item.equipmentSlotIndex then inv = item.equipmentSlotIndex
        elseif item.bagID and item.slotIndex then bag, slot = item.bagID, item.slotIndex end
    else
        local id = item_id_of(item)
        if id then bag, slot = find_item(id)
        elseif type(item) == "string" then bag, slot = find_by_name(item) end
        if bag == nil and slot then inv, slot = slot, nil end
    end
    if inv then
        if not GetInventoryItemLink("player", inv) then return false end
        UseInventoryItem(inv)
    elseif bag and slot then
        if not GetContainerItemLink(bag, slot) then return false end
        UseContainerItem(bag, slot)
    else
        return false
    end
    __classicapi_cast_at_cursor()
    return true
end

local repairScan
function GetInventoryItemRepairCost(slot)
    if not repairScan then
        repairScan = CreateFrame("GameTooltip", "ClassicAPIRepairScan", nil, "GameTooltipTemplate")
    end
    repairScan:SetOwner(WorldFrame, "ANCHOR_NONE")
    local _, _, cost = repairScan:SetInventoryItem("player", slot)
    repairScan:Hide()
    return cost or 0
end

function GetMacroBody(macro)
    local index = type(macro) == "number" and macro or GetMacroIndexByName(macro)
    if not index or index == 0 then return nil end
    local _, _, body = GetMacroInfo(index)
    return body
end

-- GetMacroSpell(macro) -> name, rank, spellID of the #show / first /cast spell the player knows.
function GetMacroSpell(macro)
    local body = GetMacroBody(macro)
    if not body then return nil end
    local spell
    for line in string.gfind(body, "[^\n]+") do
        local _, _, s = string.find(line, "^#show%a*%s+(.+)$")
        if not s then _, _, s = string.find(line, "^/cast%s+(.+)$") end
        if not s then _, _, s = string.find(line, "CastSpellByName%(%s*[\"'](.-)[\"']") end
        if s then
            s = string.gsub(s, "%[.-%]%s*", "")
            s = string.gsub(s, "^!", "")
            s = string.gsub(s, ";.*$", "")
            spell = s
            break
        end
    end
    if not spell or spell == "" then return nil end
    local name, rank, _, _, _, _, _, _, _, id = GetSpellInfo(spell)
    if not name then return nil end
    return name, rank, id
end

-- GetCursorInfo(): what the last pickup put on the cursor, while the cursor still holds it.
do
    local held
    local function remember(kind, a, b, c)
        held = { kind, a, b, c }
    end
    local function hook(name, f)
        local stock = getglobal(name)
        if not stock then return end
        setglobal(name, function(a1, a2, a3, a4)
            local had = CursorHasItem() or CursorHasSpell()
            stock(a1, a2, a3, a4)
            if not had then f(a1, a2, a3, a4) end
        end)
    end
    hook("PickupContainerItem", function(bag, slot)
        local link = GetContainerItemLink(bag, slot)
        if link then remember("item", item_id_of(link), link) end
    end)
    hook("PickupInventoryItem", function(slot)
        local link = GetInventoryItemLink("player", slot)
        if link then remember("item", item_id_of(link), link) end
    end)
    hook("PickupSpell", function(slot, book)
        remember("spell", slot, book or "spell", spell_id_of_slot(slot, book))
    end)
    hook("PickupMacro", function(index) remember("macro", index) end)
    hook("PickupPlayerMoney", function(amount) remember("money", amount) end)
    function GetCursorInfo()
        if not held then return nil end
        if held[1] == "money" then
            if GetCursorMoney and GetCursorMoney() > 0 then return "money", GetCursorMoney() end
            held = nil
            return nil
        end
        if (held[1] == "item" and not CursorHasItem()) or (held[1] ~= "item" and not CursorHasSpell()) then
            held = nil
            return nil
        end
        return held[1], held[2], held[3], held[4]
    end
end

-- ── Input ────────────────────────────────────────────────────────────────────────────────
local BUTTONS = { LeftButton = 1, RightButton = 2, MiddleButton = 4, Button4 = 8, Button5 = 16 }
local IDS = { 1, 2, 4, 8, 16 }
function IsMouseButtonDown(button)
    local bits = __classicapi_mouse()
    if button == nil then return bits ~= 0 end
    local bit = type(button) == "number" and IDS[button] or BUTTONS[button]
    return bit ~= nil and B(bits, bit) ~= 0
end

-- GetMouseButtonClicked(): arg1 inside a click handler.
function GetMouseButtonClicked()
    if type(arg1) == "string" and (BUTTONS[arg1] or arg1 == "UNKNOWN") then return arg1 end
    return nil
end

local MODIFIED = { SELFCAST = "ALT", FOCUSCAST = "NONE", AUTOLOOTTOGGLE = "SHIFT",
    MAILAUTOLOOTTOGGLE = "SHIFT", STICKYCAMERA = "CTRL", CHATLINK = "SHIFT", DRESSUP = "CTRL",
    SOCKETITEM = "SHIFT", SPLITSTACK = "SHIFT", PICKUPACTION = "SHIFT", PICKUPITEM = "SHIFT",
    COMPAREITEMS = "SHIFT", OPENALLBAGS = "SHIFT", QUESTWATCHTOGGLE = "SHIFT" }
function IsModifiedClick(action)
    local want = MODIFIED[action or ""] or "NONE"
    if want == "NONE" then return false end
    local _, _, mod = string.find(want, "^(%a+)")
    if mod == "SHIFT" then return IsShiftKeyDown() and true or false end
    if mod == "CTRL" then return IsControlKeyDown() and true or false end
    if mod == "ALT" then return IsAltKeyDown() and true or false end
    return false
end

function FlashClientIcon() end

-- ── Units ────────────────────────────────────────────────────────────────────────────────
function IsUnitToken(token)
    if type(token) ~= "string" then return false end
    local ok, exists = pcall(UnitExists, token)
    return ok and string.sub(token, 1, 2) ~= "0x"
end

local function field(unit, name)
    if not GetUnitField then return nil end
    local ok, v = pcall(GetUnitField, unit, name)
    return ok and v or nil
end

function UnitHealthMissing(unit)
    return math.max(0, (UnitHealthMax(unit) or 0) - (UnitHealth(unit) or 0))
end
function UnitPowerMissing(unit)
    return math.max(0, (UnitManaMax(unit) or 0) - (UnitMana(unit) or 0))
end

function UnitCreatureID(unit)
    local g = UnitGUID(unit)
    if not g or UnitIsPlayer(unit) then return nil end
    return tonumber(string.sub(g, 7, 12), 16)
end

local CREATURE_TYPES = { Beast = 1, Dragonkin = 2, Demon = 3, Elemental = 4, Giant = 5, Undead = 6,
    Humanoid = 7, Critter = 8, Mechanical = 9, ["Not specified"] = 10, Totem = 11 }
function UnitCreatureTypeID(unit)
    local t = UnitCreatureType(unit)
    return t and CREATURE_TYPES[t] or nil
end

function UnitCreatedBySpell(unit) return field(unit, "createdBySpell") end
function UnitSpellHaste(unit)
    local m = field(unit, "modCastSpeed")
    if not m or m <= 0 then return 0 end
    return (1 / m - 1) * 100
end
function UnitStandState(unit)
    local b = field(unit, "bytes1")
    return b and B(b, 0xFF) or 0
end

function UnitDistanceSquared(unit)
    if not __unitxp_distance or not UnitExists(unit) then return 0, false end
    local d = __unitxp_distance("player", unit, "Gaussian")
    if not d then return 0, false end
    return math.floor(d * d), true
end

function UnitInLineOfSight(unit)
    if not __unitxp_insight or not UnitExists(unit) then return nil end
    return __unitxp_insight("player", unit)
end

function UnitTokenFromName(name)
    if type(name) ~= "string" then return nil end
    local tokens = { "player", "pet", "target", "focus", "mouseover" }
    for i = 1, 4 do table.insert(tokens, "party" .. i) end
    for i = 1, 40 do table.insert(tokens, "raid" .. i) end
    for _, t in ipairs(tokens) do
        if UnitExists(t) and UnitName(t) == name then return t end
    end
end

function GetPlayerInfoByGUID(guid)
    local t = UnitTokenFromGUID and UnitTokenFromGUID(guid)
    if not t or not UnitIsPlayer(t) then return nil end
    local lc, ec = UnitClass(t)
    local lr, er = UnitRace(t)
    local name, realm = UnitName(t)
    return lc, ec, lr, er, UnitSex(t), name, realm or ""
end

function TargetNearest() TargetNearestEnemy() end

function GetInstanceInfo()
    local inInstance, kind = IsInInstance()
    local name = GetRealZoneText() or ""
    local t = inInstance and (kind or "party") or "none"
    local max = t == "raid" and 40 or (t == "party" and 5 or 0)
    return name, t, 1, "Normal", max, false, false, 0, max
end

-- ── Auras ────────────────────────────────────────────────────────────────────────────────
C_UnitAuras = C_UnitAuras or {}
C_UnitAuras.GetUnitAuraBySpellID = C_UnitAuras.GetUnitAuraBySpellID or function(unit, spellId, filter)
    for _, f in ipairs(filter and { filter } or { "HELPFUL", "HARMFUL" }) do
        local i = 1
        while true do
            local a = C_UnitAuras.GetAuraDataByIndex(unit, i, f)
            if not a then break end
            if a.spellId == spellId then return a end
            i = i + 1
        end
    end
end
GetUnitAuraBySpellID = GetUnitAuraBySpellID or C_UnitAuras.GetUnitAuraBySpellID

-- ── Equipment sets ───────────────────────────────────────────────────────────────────────
C_Container.GetContainerItemEquipmentSetInfo = C_Container.GetContainerItemEquipmentSetInfo
    or function(bag, slot)
        if not C_EquipmentSet or not C_EquipmentSet.GetEquipmentSetIDs then return false end
        local guid = __classicapi_item_guid(bag, slot)
        if not guid then return false end
        local names = {}
        for _, id in ipairs(C_EquipmentSet.GetEquipmentSetIDs()) do
            local locs = C_EquipmentSet.GetItemLocations(id)
            local name = C_EquipmentSet.GetEquipmentSetInfo(id)
            for _, code in pairs(locs) do
                if code > 1 then
                    local inBag = B(code, 0x200000) ~= 0
                    local b = inBag and math.floor(code / 256) - math.floor(code / 65536) * 256 or nil
                    if inBag and B(code, 0x400000) ~= 0 then b = b + 4 end
                    local s = B(code, 0xFF)
                    if inBag and b == bag and s == slot then table.insert(names, name) break end
                end
            end
        end
        if table.getn(names) == 0 then return false end
        return true, table.concat(names, PLAYER_LIST_DELIMITER or ", ")
    end

-- UnitInBattleground([unit[, partyIndex]]) -> raid index | nil (pvp/Battleground.cpp): the unit's
-- place in the raid while the map is a battleground; only the home group (index 1) has one.
function UnitInBattleground(unit, partyIndex)
    if unit ~= nil and type(unit) ~= "string" and type(unit) ~= "number" then
        error("Usage: local result = UnitInBattleground([unit, partyIndex])", 2)
    end
    if partyIndex ~= nil and type(partyIndex) ~= "number" then
        error("Usage: local result = UnitInBattleground([unit, partyIndex])", 2)
    end
    if partyIndex ~= nil and math.floor(partyIndex) ~= 1 then return nil end
    local guid = unit and UnitGUID(tostring(unit))
    if not guid then return nil end
    local _, kind = IsInInstance()
    if kind ~= "pvp" then return nil end
    for i = 1, GetNumRaidMembers() do
        if UnitGUID("raid" .. i) == guid then return i end
    end
    return nil
end

-- GetFontInfo(font or name) -> {height, outline, color, shadow} (font/Info.cpp): a Font object's
-- paint as GetFont, GetTextColor and the shadow getters read it; nil for an unknown name.
function GetFontInfo(font)
    local t = type(font)
    if t == "string" then
        font = __classicapi_font(font)
        if not font then return nil end
    elseif t == "table" then
        if not (font.GetObjectType and font:GetObjectType() == "Font") then return end
    else
        error("Usage: GetFontInfo(font or name);", 2)
    end
    local _, height, flags = font:GetFont()
    local r, g, b, a = font:GetTextColor()
    local info = {
        height = math.floor(height or 0),
        outline = flags or "",
        color = { r = r or 1, g = g or 1, b = b or 1, a = a or 1 },
    }
    local x, y = font:GetShadowOffset()
    if (x or 0) ~= 0 or (y or 0) ~= 0 then
        local sr, sg, sb, sa = font:GetShadowColor()
        info.shadow = { x = x, y = y, color = { r = sr or 0, g = sg or 0, b = sb or 0, a = sa or 1 } }
    end
    return info
end
