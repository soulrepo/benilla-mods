-- Loaded after grom's helper files, over what they define.

-- LinkUtil.RegisterLinkHandler(type, handler): a click on |H<type>:...|h calls
-- handler(link, text, { linkType, options }).
LinkUtil = LinkUtil or {}
do
    local handlers = {}
    function LinkUtil.RegisterLinkHandler(linkType, f) handlers[linkType] = f end
    local stock = SetItemRef
    function SetItemRef(link, text, button)
        local _, _, kind, options = string.find(link or "", "^([^:]+):?(.*)$")
        local h = kind and handlers[kind]
        if h then return h(link, text, { linkType = kind, options = options }, button) end
        return stock(link, text, button)
    end
end

-- The later clients' combat log unit flags and filters (Blizzard_CombatLog's constants).
do
    local B = bit.bor
    local K = {
        COMBATLOG_OBJECT_AFFILIATION_MINE = 0x1, COMBATLOG_OBJECT_AFFILIATION_PARTY = 0x2,
        COMBATLOG_OBJECT_AFFILIATION_RAID = 0x4, COMBATLOG_OBJECT_AFFILIATION_OUTSIDER = 0x8,
        COMBATLOG_OBJECT_AFFILIATION_MASK = 0xF,
        COMBATLOG_OBJECT_REACTION_FRIENDLY = 0x10, COMBATLOG_OBJECT_REACTION_NEUTRAL = 0x20,
        COMBATLOG_OBJECT_REACTION_HOSTILE = 0x40, COMBATLOG_OBJECT_REACTION_MASK = 0xF0,
        COMBATLOG_OBJECT_CONTROL_PLAYER = 0x100, COMBATLOG_OBJECT_CONTROL_NPC = 0x200,
        COMBATLOG_OBJECT_CONTROL_MASK = 0x300,
        COMBATLOG_OBJECT_TYPE_PLAYER = 0x400, COMBATLOG_OBJECT_TYPE_NPC = 0x800,
        COMBATLOG_OBJECT_TYPE_PET = 0x1000, COMBATLOG_OBJECT_TYPE_GUARDIAN = 0x2000,
        COMBATLOG_OBJECT_TYPE_OBJECT = 0x4000, COMBATLOG_OBJECT_TYPE_MASK = 0xFC00,
        COMBATLOG_OBJECT_TARGET = 0x10000, COMBATLOG_OBJECT_FOCUS = 0x20000,
        COMBATLOG_OBJECT_MAINTANK = 0x40000, COMBATLOG_OBJECT_MAINASSIST = 0x80000,
        COMBATLOG_OBJECT_NONE = 0x80000000, COMBATLOG_OBJECT_SPECIAL_MASK = 0xFFFF0000,
    }
    for i = 1, 8 do K["COMBATLOG_OBJECT_RAIDTARGET" .. i] = 0x100000 * 2 ^ (i - 1) end
    for k, v in pairs(K) do if getglobal(k) == nil then setglobal(k, v) end end
    local any_aff = B(K.COMBATLOG_OBJECT_AFFILIATION_PARTY, K.COMBATLOG_OBJECT_AFFILIATION_RAID,
        K.COMBATLOG_OBJECT_AFFILIATION_OUTSIDER)
    local any_type = B(K.COMBATLOG_OBJECT_TYPE_PLAYER, K.COMBATLOG_OBJECT_TYPE_NPC,
        K.COMBATLOG_OBJECT_TYPE_PET, K.COMBATLOG_OBJECT_TYPE_GUARDIAN, K.COMBATLOG_OBJECT_TYPE_OBJECT)
    local any_control = B(K.COMBATLOG_OBJECT_CONTROL_PLAYER, K.COMBATLOG_OBJECT_CONTROL_NPC)
    local F = {
        COMBATLOG_FILTER_ME = B(K.COMBATLOG_OBJECT_AFFILIATION_MINE, K.COMBATLOG_OBJECT_REACTION_FRIENDLY,
            K.COMBATLOG_OBJECT_CONTROL_PLAYER, K.COMBATLOG_OBJECT_TYPE_PLAYER),
        COMBATLOG_FILTER_MINE = B(K.COMBATLOG_OBJECT_AFFILIATION_MINE, K.COMBATLOG_OBJECT_REACTION_FRIENDLY,
            K.COMBATLOG_OBJECT_CONTROL_PLAYER, K.COMBATLOG_OBJECT_TYPE_PLAYER, K.COMBATLOG_OBJECT_TYPE_OBJECT),
        COMBATLOG_FILTER_MY_PET = B(K.COMBATLOG_OBJECT_AFFILIATION_MINE, K.COMBATLOG_OBJECT_REACTION_FRIENDLY,
            K.COMBATLOG_OBJECT_CONTROL_PLAYER, K.COMBATLOG_OBJECT_TYPE_GUARDIAN, K.COMBATLOG_OBJECT_TYPE_PET),
        COMBATLOG_FILTER_FRIENDLY_UNITS = B(any_aff, K.COMBATLOG_OBJECT_REACTION_FRIENDLY, any_control, any_type),
        COMBATLOG_FILTER_HOSTILE_UNITS = B(any_aff, K.COMBATLOG_OBJECT_REACTION_HOSTILE,
            K.COMBATLOG_OBJECT_CONTROL_NPC, any_type),
        COMBATLOG_FILTER_HOSTILE_PLAYERS = B(any_aff, K.COMBATLOG_OBJECT_REACTION_HOSTILE,
            K.COMBATLOG_OBJECT_CONTROL_PLAYER, any_type),
        COMBATLOG_FILTER_NEUTRAL_UNITS = B(any_aff, K.COMBATLOG_OBJECT_REACTION_NEUTRAL, any_control, any_type),
        COMBATLOG_FILTER_UNKNOWN_UNITS = K.COMBATLOG_OBJECT_NONE,
        COMBATLOG_FILTER_EVERYTHING = 0xFFFFFFFF,
    }
    for k, v in pairs(F) do if getglobal(k) == nil then setglobal(k, v) end end
    if MAX_COMBATLOG_FILTERS == nil then MAX_COMBATLOG_FILTERS = 25 end
end

Enum = Enum or {}
Enum.PowerType = Enum.PowerType or { HealthCost = -2, None = -1, Mana = 0, Rage = 1, Focus = 2,
    Energy = 3, Happiness = 4, ComboPoints = 14, Alternate = 10 }

-- GetCurrentChatEvent() -> event, arg1..arg12 of the CHAT_MSG event being dispatched, or nil.
-- 1.12's chat events carry no line id or guid, so those are nil.
function GetCurrentChatEvent()
    if type(event) == "string" and string.sub(event, 1, 9) == "CHAT_MSG_" then
        return event, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, nil, nil, nil
    end
    return nil
end

-- IsSpellOverlayed(spellID): the later clients' proc glow; 1.12 has none.
IsSpellOverlayed = IsSpellOverlayed or function() return false end

-- DirtiableMixin: MarkDirty defers the dirty method to the next frame, once however many marks.
DirtiableMixin = DirtiableMixin or {}
function DirtiableMixin:SetDirtyMethod(method) self.dirtyMethod = method end
function DirtiableMixin:IsDirty() return self.isDirty == true end
function DirtiableMixin:MarkClean() self.isDirty = false end
function DirtiableMixin:MarkDirty()
    if self.isDirty then return end
    self.isDirty = true
    local owner = self
    RunNextFrame(function() owner:Clean() end)
end
function DirtiableMixin:Clean()
    if not self.isDirty then return end
    self:MarkClean()
    if self.dirtyMethod then self.dirtyMethod(self) end
end

-- GetCoinTextureString(copper): the later clients draw coin icons with |T escapes, which 1.12's
-- text has none of; the coins are coloured letters here (12g 34s 56c).
local function coin_string(money)
    money = math.floor(tonumber(money) or 0)
    local g, s, c = math.floor(money / 10000), math.floor(math.mod(money, 10000) / 100), math.mod(money, 100)
    local out = {}
    if g > 0 then table.insert(out, "|cffffd700" .. g .. "g|r") end
    if s > 0 then table.insert(out, "|cffc7c7cf" .. s .. "s|r") end
    if c > 0 or table.getn(out) == 0 then table.insert(out, "|cffeda55f" .. c .. "c|r") end
    return table.concat(out, " ")
end
GetCoinTextureString = GetCoinTextureString or coin_string
GetMoneyString = GetMoneyString or coin_string
C_CurrencyInfo = C_CurrencyInfo or {}
C_CurrencyInfo.GetCoinTextureString = C_CurrencyInfo.GetCoinTextureString or coin_string

-- C_UnitAuras.GetAuraDispelTypeColor(dispelType): DebuffTypeColor's colour as a ColorMixin.
C_UnitAuras = C_UnitAuras or {}
C_UnitAuras.GetAuraDispelTypeColor = C_UnitAuras.GetAuraDispelTypeColor or function(kind)
    local t = DebuffTypeColor or {}
    local c = (kind and kind ~= "" and t[kind]) or t["none"] or { r = 0.8, g = 0, b = 0 }
    return CreateColor(c.r, c.g, c.b, 1)
end
UnitAuraBySlot = UnitAuraBySlot or C_UnitAuras.UnitAuraBySlot

-- Later clients' constants.
COMBAT_LABEL = COMBAT_LABEL or COMBAT or "Combat"
INVSLOT_FIRST_EQUIPPED = INVSLOT_FIRST_EQUIPPED or 1
INVSLOT_LAST_EQUIPPED = INVSLOT_LAST_EQUIPPED or 19
INVSLOT_AMMO = INVSLOT_AMMO or 0
INVSLOT_HEAD = INVSLOT_HEAD or 1
INVSLOT_NECK = INVSLOT_NECK or 2
INVSLOT_SHOULDER = INVSLOT_SHOULDER or 3
INVSLOT_BODY = INVSLOT_BODY or 4
INVSLOT_CHEST = INVSLOT_CHEST or 5
INVSLOT_WAIST = INVSLOT_WAIST or 6
INVSLOT_LEGS = INVSLOT_LEGS or 7
INVSLOT_FEET = INVSLOT_FEET or 8
INVSLOT_WRIST = INVSLOT_WRIST or 9
INVSLOT_HAND = INVSLOT_HAND or 10
INVSLOT_FINGER1 = INVSLOT_FINGER1 or 11
INVSLOT_FINGER2 = INVSLOT_FINGER2 or 12
INVSLOT_TRINKET1 = INVSLOT_TRINKET1 or 13
INVSLOT_TRINKET2 = INVSLOT_TRINKET2 or 14
INVSLOT_BACK = INVSLOT_BACK or 15
INVSLOT_MAINHAND = INVSLOT_MAINHAND or 16
INVSLOT_OFFHAND = INVSLOT_OFFHAND or 17
INVSLOT_RANGED = INVSLOT_RANGED or 18
INVSLOT_TABARD = INVSLOT_TABARD or 19

-- UnitHasIncomingResurrection(unit): 1.12 sends no resurrection-pending state.
UnitHasIncomingResurrection = UnitHasIncomingResurrection or function() return false end

-- UnitPower(unit [, powerType]) / UnitPowerMax: the unit's own power type is what 1.12 sends
-- (UnitMana); another type reads 0.
UnitPower = UnitPower or function(unit, kind)
    if kind == nil or kind == UnitPowerType(unit) then return UnitMana(unit) or 0 end
    return 0
end
UnitPowerMax = UnitPowerMax or function(unit, kind)
    if kind == nil or kind == UnitPowerType(unit) then return UnitManaMax(unit) or 0 end
    return 0
end
