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

-- C_Reputation.GetLastStandingChange(): while the change is told, by its line, word or event.
ns("C_Reputation").GetLastStandingChange = function()
    local faction, standing, delta = __classicapi_standing_now()
    if faction then return faction, standing, delta end
end

-- Chat --------------------------------------------------------------------------------------

function GetCurrentChatGUID()
    local guid = __classicapi_chat_sender()
    if guid then return guid end
end

-- Totems ------------------------------------------------------------------------------------

do
    local span = __classicapi_totem_span
    function GetTotemDuration(slot)
        slot = tonumber(slot)
        if not slot then error("Usage: local duration = GetTotemDuration(slot)", 2) end
        if slot < 1 or slot >= 5 then return end
        local start, duration = span(floor(slot))
        if not start or duration == 0 then return end
        local d = C_DurationUtil.CreateDuration()
        d:SetTimeFromStart(start, duration)
        return d
    end
end

-- Units -------------------------------------------------------------------------------------

local function unit_arg(unit, optional, usage)
    if type(unit) ~= "string" and not (optional and unit == nil) then error(usage, 3) end
    return unit
end
function UnitIsInteractable(unit)
    unit = unit_arg(unit, true, "Usage: local result = UnitIsInteractable([unit])")
    local _, interact = __classicapi_cursor_over(unit)
    return interact
end
function UnitIsGameObject(unit)
    unit = unit_arg(unit, true, "Usage: local result = UnitIsGameObject([unit])")
    local _, _, _, _, object = __classicapi_cursor_over(unit)
    return object
end
function UnitIsInInteractRange(unit)
    unit = unit_arg(unit, false, "Usage: local result = UnitIsInInteractRange(unit)")
    local _, _, now = __classicapi_cursor_over(unit)
    return now
end

-- SetUnitCursorTexture(texture, unit[, style, includeLowPriority]) (unit/CursorTexture.cpp).
__classicapi_register_cvar("SoftTargetLowPriorityIcons", "0")
function SetUnitCursorTexture(texture, unit, style, low)
    if type(unit) ~= "string" then
        error("Usage: SetUnitCursorTexture(texture, unit[, style[, includeLowPriority]])", 2)
    end
    if low == nil then low = GetCVar("SoftTargetLowPriorityIcons") ~= "0" end
    local stem, _, _, pointer = __classicapi_cursor_over(unit)
    local has = stem ~= nil and (not pointer or (low and true or false))
    texture:SetTexture(has and "Interface\\Cursor\\" .. stem or nil)
    return has
end

-- SetInventoryPortraitTexture(texture, unit, slot): 1.12's function, reading its unit rightly.
function SetInventoryPortraitTexture(texture, unit, slot)
    SetInventoryPortaitTexture(texture, unit, slot)
    local icon = GetInventoryItemTexture(unit, slot)
    if icon then SetPortraitToTexture(texture, icon) end
end

function IsDesaturateSupported() return 1 end

-- Average item level (item/AverageLevel.cpp) ------------------------------------------------

do
    local total, equipped, dirty = 0, 0, true
    local max = math.max
    local function item_id(link)
        if not link then return nil end
        local _, _, id = string.find(link, "item:(%d+)")
        return tonumber(id)
    end
    local function calculate(links)
        local best, second = {}, {}
        for i = 1, table.getn(links) do
            local kind, level = __classicapi_item_slot(links[i])
            if not kind then return nil end
            if kind ~= 0 and kind ~= 18 and __classicapi_can_use_item(links[i]) then
                if level > (best[kind] or 0) then
                    second[kind], best[kind] = best[kind], level
                elseif level > (second[kind] or 0) then
                    second[kind] = level
                end
            end
        end
        local function b(k) return best[k] or 0 end
        local main, off
        if IsPlayerSpell and IsPlayerSpell(674) then
            local w = { b(21), max(b(14), b(22), b(23)), b(13), second[13] or 0 }
            table.sort(w, function(x, y) return x > y end)
            main, off = w[1], w[2]
        else
            main, off = max(b(21), b(13)), max(b(23), b(14))
        end
        local sum = max(b(26), b(28), b(25), b(15)) + max(b(5), b(20))
            + (second[11] or 0) + (second[12] or 0)
        for _, k in ipairs({ 1, 2, 3, 6, 7, 8, 9, 10, 11, 12, 16 }) do sum = sum + b(k) end
        return max((sum + main + off) / 17, (sum + b(17)) / 16)
    end
    local function refresh()
        dirty = false
        local worn, all = {}, {}
        for slot = 1, 19 do
            local id = item_id(GetInventoryItemLink("player", slot))
            if id then table.insert(worn, id); table.insert(all, id) end
        end
        for bag = -1, 10 do
            for slot = 1, GetContainerNumSlots(bag) or 0 do
                local id = item_id(GetContainerItemLink(bag, slot))
                if id then table.insert(all, id) end
            end
        end
        local t, e = calculate(all), calculate(worn)
        if not t or not e then dirty = true; return end
        local changed = t ~= total or e ~= equipped
        total, equipped = t, e
        return changed
    end
    function GetAverageItemLevel()
        if dirty then refresh() end
        return total, equipped, total
    end
    local f = CreateFrame("Frame")
    for _, e in ipairs({ "BAG_UPDATE_DELAYED", "PLAYER_ENTERING_WORLD", "PLAYER_LEVEL_UP", "SKILL_LINES_CHANGED",
        "SPELLS_CHANGED", "UPDATE_FACTION", "ITEM_DATA_LOAD_RESULT" }) do f:RegisterEvent(e) end
    f:RegisterEvent("UNIT_INVENTORY_CHANGED")
    f:SetScript("OnEvent", function()
        if event == "UNIT_INVENTORY_CHANGED" and arg1 ~= "player" then return end
        if event == "ITEM_DATA_LOAD_RESULT" and not dirty then return end
        dirty = true
        f:Show()
    end)
    f:SetScript("OnUpdate", function()
        f:Hide()
        if dirty and refresh() then __classicapi_fire("PLAYER_AVG_ITEM_LEVEL_UPDATE") end
    end)
    f:Hide()
end

-- Keys --------------------------------------------------------------------------------------

do
    local SIDES = { LSHIFT = 1, RSHIFT = 2, LCTRL = 4, RCTRL = 8, LALT = 16, RALT = 32 }
    local MOUSE = { LeftButton = 1, RightButton = 2, MiddleButton = 4, Button4 = 8, Button5 = 16 }
    local NAMED = {}
    for _, n in ipairs({ "SPACE", "NUMPADPLUS", "NUMPADMINUS", "NUMPADMULTIPLY", "NUMPADDIVIDE", "NUMPADDECIMAL",
        "NUMPADEQUALS", "ESCAPE", "ENTER", "BACKSPACE", "TAB", "LEFT", "UP", "RIGHT", "DOWN", "INSERT", "DELETE",
        "HOME", "END", "PAGEUP", "PAGEDOWN", "CAPSLOCK", "NUMLOCK", "PRINTSCREEN" }) do NAMED[n] = true end
    -- IsKeyDown(name[, excludeBindingState]) (input/KeyState.cpp): nothing for an unknown name.
    function IsKeyDown(name)
        if type(name) ~= "string" and type(name) ~= "number" then
            error("Usage: IsKeyDown(keyOrMouseName [, excludeCurrentBindingState])", 2)
        end
        name = tostring(name)
        if string.len(name) == 1 and name > " " then return __classicapi_key_held(name) end
        local up = string.upper(name)
        if SIDES[up] then return flag_set(__classicapi_keys(), SIDES[up]) end
        if up == "LMETA" or up == "RMETA" or string.find(up, "^OEM[1-8]")
            or up == "OEMCOMMA" or up == "OEMPERIOD" then return false end
        if NAMED[up] or string.find(up, "^NUMPAD[0-9]") then
            return __classicapi_key_held(NAMED[up] and up or string.sub(up, 1, 7))
        end
        local _, _, n = string.find(name, "^F(%d+)")
        n = tonumber(n)
        if n and n >= 1 and n <= 19 then return __classicapi_key_held("F" .. n) end
        if MOUSE[name] then return flag_set(__classicapi_mouse_held(), MOUSE[name]) end
    end
end

-- Binding contexts (bindings/Context.cpp): no command of the client names one.
do
    local K = ns("C_KeyBindings")
    Enum.BindingContext = Enum.BindingContext or { None = 0, HousingEditor = 1, HousingEditorBasicDecorMode = 2,
        HousingEditorExpertDecorMode = 3, HousingEditorCustomizeMode = 4, HousingEditorCleanupMode = 5,
        HousingEditorLayoutMode = 6, HousingEditorBasicAndExpertDecorMode = 7,
        HousingEditorExteriorCustomizationMode = 8, GamepadModeInGameCore = 9 }
    local active = { [0] = true }
    local function read(context, usage)
        context = whole(context)
        if not context or context < 0 or context > 9 then error(usage, 3) end
        return context
    end
    function K.ActivateBindingContext(c)
        active[read(c, "Usage: C_KeyBindings.ActivateBindingContext(newContext)")] = true
    end
    function K.DeactivateBindingContext(c)
        active[read(c, "Usage: C_KeyBindings.DeactivateBindingContext(context)")] = nil
    end
    function K.IsBindingContextActive(c)
        return active[read(c, "Usage: local isActive = C_KeyBindings.IsBindingContextActive(context)")] or false
    end
    K.GetBindingContextForAction = function(action)
        if type(action) ~= "string" then
            error("Usage: local context = C_KeyBindings.GetBindingContextForAction(action)", 2)
        end
        return nil
    end
end

-- Settings ----------------------------------------------------------------------------------

ns("C_AutoLoot").SetUseAutoLootToggle = function(on) __classicapi_auto_loot(on and on ~= 0 and true or false) end

do
    local V = ns("C_CVar")
    local function resolve(name, usage)
        if type(name) ~= "string" and type(name) ~= "number" then error(usage, 3) end
        local ok, value = pcall(GetCVar, name)
        if not ok or value == nil then error("Couldn't find CVar named '" .. name .. "'", 3) end
        return value
    end
    -- C_CVar.SetTempCVar(name, value): the value stands until removed and is never saved.
    function V.SetTempCVar(name, value)
        local now = resolve(name, 'Usage: C_CVar.SetTempCVar("cvar", value)')
        if type(value) ~= "string" and type(value) ~= "number" then value = "0" end
        local temp, saved = __classicapi_held_temp(name)
        if not temp or temp ~= now then saved = now end
        SetCVar(name, value)
        __classicapi_temp_cvar(name, GetCVar(name), saved)
    end
    function V.RemoveTempCVar(name)
        local now = resolve(name, 'Usage: C_CVar.RemoveTempCVar("cvar")')
        local temp, saved = __classicapi_held_temp(name)
        if not temp then return end
        __classicapi_temp_cvar(name)
        if temp == now then SetCVar(name, saved) end
    end
end

do
    local N = ns("C_NamePlate")
    function N.GetNamePlateSize()
        local w, h = __classicapi_plate_size()
        if w then return w, h end
        return 128, 32
    end
    function N.SetNamePlateSize(w, h)
        w, h = tonumber(w), tonumber(h)
        if not w or not h then error("Usage: C_NamePlate.SetNamePlateSize(width, height)", 2) end
        __classicapi_plate_size(w, h)
    end
end

-- C_InputInterfaceStyle (input/InterfaceStyle.cpp).
__classicapi_register_cvar("InputDeviceInterfaceStyle", "0")
Enum.InputDeviceInterfaceType = Enum.InputDeviceInterfaceType or { Mkb = 0, Gamepad = 1 }
do
    local style = GetCVar("InputDeviceInterfaceStyle") == "1" and 1 or 0
    ns("C_InputInterfaceStyle").GetCurrentStyle = function() return style end
end

-- Trade skill filters (tradeskill/Filter.cpp) -----------------------------------------------

do
    local state = { line = 0, makeable = false, ups = false, min = 0, max = 0, name = "" }
    local MODS = { [0] = "ITEM_MOD_MANA", [1] = "ITEM_MOD_HEALTH", [3] = "ITEM_MOD_AGILITY",
        [4] = "ITEM_MOD_STRENGTH", [5] = "ITEM_MOD_INTELLECT", [6] = "ITEM_MOD_SPIRIT", [7] = "ITEM_MOD_STAMINA" }
    local SCHOOLS = { [2] = "resistanceFire", [3] = "resistanceNature", [4] = "resistanceFrost",
        [5] = "resistanceShadow", [6] = "resistanceArcane" }
    local TRIGGERS = { [0] = "ITEM_SPELL_TRIGGER_ONUSE", [1] = "ITEM_SPELL_TRIGGER_ONEQUIP",
        [2] = "ITEM_SPELL_TRIGGER_ONPROC" }
    local function text(key) return getglobal(key) or key end
    local function has(s, name)
        return s and s ~= "" and string.find(__classicapi_search_fold(s, GetLocale()), name, 1, true) ~= nil
    end
    local function current()
        local line = __classicapi_trade_recipes()
        if line ~= 0 and line ~= state.line then
            state.line, state.makeable, state.min, state.max, state.name = line, false, 0, 0, ""
        end
        return state
    end
    local function item_matches(t, name)
        for kind, value in pairs(t.stats) do
            if value > 0 and MODS[kind] and has(string.format(text(MODS[kind]), 43, value), name) then return true end
        end
        local all, same = t.resistanceHoly, true
        for s = 2, 6 do same = same and t[SCHOOLS[s]] == all end
        if not same then
            for s = 2, 6 do
                local v = t[SCHOOLS[s]]
                if v ~= 0 and has(string.format(text("ITEM_RESIST_SINGLE"), v > 0 and 43 or 45, math.abs(v),
                    text("SPELL_SCHOOL" .. s .. "_CAP")), name) then return true end
            end
        elseif all ~= 0 and has(string.format(text("ITEM_RESIST_ALL"), all > 0 and 43 or 45, math.abs(all)), name) then
            return true
        end
        for _, s in ipairs(t.spells) do
            local id, description = __classicapi_spell_text(s.id)
            if id then
                local prefix = TRIGGERS[s.trigger]
                if has((prefix and text(prefix) .. " " or "") .. (description or ""), name) then return true end
            end
        end
        return has(t.description, name)
    end
    local function passes(row)
        local item = row[2] ~= 0 and __classicapi_item_data(row[2]) or nil
        if item and (state.min ~= 0 and item.requiredLevel < state.min
            or state.max ~= 0 and item.requiredLevel > state.max) then return false end
        if state.name == "" then return true end
        if item and item_matches(item, state.name) then return true end
        for i = 3, table.getn(row) do if has(row[i], state.name) then return true end end
        local _, description = __classicapi_spell_text(row[1])
        return has(description, state.name) or false
    end
    local function apply()
        local verdicts
        if state.name ~= "" or state.min ~= 0 or state.max ~= 0 then
            verdicts = {}
            local _, rows = __classicapi_trade_recipes()
            for _, row in ipairs(rows or {}) do verdicts[row[1]] = passes(row) end
        end
        __classicapi_trade_filter(state.line, state.makeable, state.ups, verdicts)
    end
    local function told() __classicapi_fire("TRADE_SKILL_UPDATE") end
    local function flag(on) return on == nil or (on and on ~= 0 and true or false) end
    local function set(key, on)
        current()
        on = flag(on)
        if state[key] == on then return end
        state[key] = on
        apply(); told()
    end
    function TradeSkillOnlyShowMakeable(on) set("makeable", on) end
    function TradeSkillOnlyShowSkillUps(on) set("ups", on) end
    function SetTradeSkillItemLevelFilter(min, max)
        min, max = tonumber(min), tonumber(max)
        if not min or not max then error("Usage: SetTradeSkillItemLevelFilter(minLevel, maxLevel)", 2) end
        min, max = floor(min + 0.5), floor(max + 0.5)
        current()
        if min == state.min and max == state.max then return end
        state.min, state.max = min, max
        apply(); told()
    end
    function SetTradeSkillItemNameFilter(name)
        current()
        name = name ~= nil and type(name) ~= "table" and __classicapi_search_fold(tostring(name), GetLocale()) or ""
        if name == state.name then return end
        state.name = name
        apply()
        __classicapi_fire("TRADE_SKILL_FILTER_UPDATE")
    end
    function GetTradeSkillItemNameFilter()
        current()
        if state.name ~= "" then return state.name end
        return nil
    end
    function GetTradeSkillItemLevelFilter() current(); return state.min, state.max end
    -- A recipe learned, or an item that came in, while a filter reads their text.
    local f = CreateFrame("Frame")
    f:RegisterEvent("TRADE_SKILL_UPDATE")
    f:SetScript("OnEvent", function() if __classicapi_trade_unread() then current(); apply() end end)
end
