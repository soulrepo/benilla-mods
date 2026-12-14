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

-- The raid icon bits of a combat log entry's raid flags (star to skull) and their mask.
for i = 1, 8 do setglobal("COMBATLOG_OBJECT_RAIDTARGET" .. i, 2 ^ (i - 1)) end
COMBATLOG_OBJECT_RAIDTARGET_MASK = COMBATLOG_OBJECT_RAIDTARGET_MASK or 0xFF

-- IsPlayerGuid(guid | unit): the guid (or token) names the player.
IsPlayerGuid = IsPlayerGuid or function(g)
    if not g then return false end
    return UnitIsUnit(g, "player") and true or false
end

-- C_PlayerCache: class, race and sex of players by name, gathered from the units, the group,
-- the guild roster, friends and /who as they are seen.
C_PlayerCache = C_PlayerCache or {}
do
    local cache = {}
    -- localized class name -> class file, read when needed: the tables fill once data loads
    local function class_of(loc)
        for _, t in ipairs({ LOCALIZED_CLASS_NAMES_MALE or {}, LOCALIZED_CLASS_NAMES_FEMALE or {} }) do
            for token, name in pairs(t) do if name == loc then return token end end
        end
    end
    local function put(name, locClass, class, locRace, race, sex)
        if not name or name == "" or name == UNKNOWN then return end
        local e = cache[name] or {}
        e[1] = locClass or e[1]
        e[2] = class or e[2] or (locClass and class_of(locClass))
        e[3] = locRace or e[3]
        e[4] = race or e[4]
        e[5] = sex or e[5]
        cache[name] = e
    end
    local function unit(u)
        if not (UnitExists(u) and UnitIsPlayer(u)) then return end
        local lc, c = UnitClass(u)
        local lr, r = UnitRace(u)
        put(UnitName(u), lc, c, lr, r, UnitSex(u))
    end
    local f = CreateFrame("Frame")
    for _, e in ipairs({ "PLAYER_ENTERING_WORLD", "PLAYER_TARGET_CHANGED", "UPDATE_MOUSEOVER_UNIT",
        "PARTY_MEMBERS_CHANGED", "RAID_ROSTER_UPDATE", "GUILD_ROSTER_UPDATE", "WHO_LIST_UPDATE",
        "FRIENDLIST_UPDATE" }) do
        f:RegisterEvent(e)
    end
    f:SetScript("OnEvent", function()
        if event == "PLAYER_TARGET_CHANGED" then unit("target")
        elseif event == "UPDATE_MOUSEOVER_UNIT" then unit("mouseover")
        elseif event == "PARTY_MEMBERS_CHANGED" then
            for i = 1, 4 do unit("party" .. i) end
        elseif event == "RAID_ROSTER_UPDATE" then
            for i = 1, 40 do unit("raid" .. i) end
        elseif event == "GUILD_ROSTER_UPDATE" then
            for i = 1, GetNumGuildMembers(true) or 0 do
                local name, _, _, _, locClass = GetGuildRosterInfo(i)
                put(name, locClass)
            end
        elseif event == "WHO_LIST_UPDATE" then
            for i = 1, GetNumWhoResults() or 0 do
                local name, _, _, locRace, locClass = GetWhoInfo(i)
                put(name, locClass, nil, locRace)
            end
        elseif event == "FRIENDLIST_UPDATE" then
            for i = 1, GetNumFriends() or 0 do
                local name, _, locClass = GetFriendInfo(i)
                put(name, locClass)
            end
        else
            unit("player")
        end
    end)
    -- GetPlayerInfoByName(name) -> localizedClass, englishClass, localizedRace, englishRace, sex
    function C_PlayerCache.GetPlayerInfoByName(name)
        if not name then return end
        local e = cache[name]
        if not e then
            local _, _, short = string.find(name, "^([^%-]+)%-")
            e = short and cache[short]
        end
        if not e then return end
        return e[1], e[2], e[3], e[4], e[5]
    end
    function C_PlayerCache.GetPlayerInfoByGUID(guid)
        if not (guid and UnitExists(guid)) then return end
        unit(guid)
        local name = UnitName(guid)
        local e = cache[name]
        if not e then return end
        return e[1], e[2], e[3], e[4], e[5], name, ""
    end
end

-- C_SwingTimer: PLAYER_SWING comes from the combat log (combatlog.lua). No range check is made
-- here, which the API answers as nil ("no check could be made", not out of range).
C_SwingTimer = C_SwingTimer or {}
C_SwingTimer.EnableRangeCheck = C_SwingTimer.EnableRangeCheck or function() end
C_SwingTimer.IsTargetWithinSwingRange = C_SwingTimer.IsTargetWithinSwingRange or function() return nil end

-- StatusBar:SetTimerDuration(duration [, interpolation [, direction]]): the bar follows a
-- C_DurationUtil duration every frame, filling with the time gone (ElapsedTime, 0) or the time
-- left (RemainingTime, 1).
do
    local ok, probe = pcall(CreateFrame, "StatusBar")
    local m = ok and getmetatable(probe) and getmetatable(probe).__index
    if ok and probe.Hide then probe:Hide() end
    if type(m) == "table" and not m.SetTimerDuration then
        local running = setmetatable({}, { __mode = "k" })
        local ticker
        local function update(bar, t)
            local d = t.duration
            local total = d:GetTotalDuration() or 0
            if total <= 0 then
                if t.lastTotal ~= -1 then
                    t.lastTotal = -1
                    bar:SetMinMaxValues(0, 1)
                end
                local v = t.direction == 1 and 0 or 1
                if t.lastVal ~= v then
                    t.lastVal = v
                    bar:SetValue(v)
                end
                return
            end
            if t.lastTotal ~= total then
                t.lastTotal = total
                bar:SetMinMaxValues(0, total)
            end
            local v
            if t.direction == 1 then
                v = d:GetRemainingDuration() or 0
                if v < 0 then v = 0 end
            else
                v = math.min(total, d:GetElapsedDuration() or 0)
            end
            if t.lastVal ~= v then
                t.lastVal = v
                bar:SetValue(v)
            end
        end
        local function tick()
            local any = false
            for bar, t in pairs(running) do
                any = true
                if bar:IsVisible() then update(bar, t) end
            end
            if not any and ticker then ticker:Hide() end
        end
        function m.SetTimerDuration(self, duration, interpolation, direction)
            if not duration then
                running[self] = nil
                if ticker and next(running) == nil then ticker:Hide() end
                return
            end
            local t = { duration = duration, direction = direction or 0 }
            running[self] = t
            if not ticker then
                ticker = CreateFrame("Frame")
                ticker:SetScript("OnUpdate", tick)
            end
            ticker:Show()
            update(self, t)
        end
        function m.ClearTimerDuration(self)
            running[self] = nil
            if ticker and next(running) == nil then ticker:Hide() end
        end
        function m.GetTimerDuration(self)
            local t = running[self]
            if t then return t.duration, t.direction end
        end
    end
end

-- C_Spell.GetSchoolString(schoolMask): the school's name.
do
    local names = { [1] = "Physical", [2] = "Holy", [4] = "Fire", [8] = "Nature", [16] = "Frost",
        [32] = "Shadow", [64] = "Arcane" }
    C_Spell.GetSchoolString = C_Spell.GetSchoolString or function(mask)
        mask = tonumber(mask) or 0
        if names[mask] then return names[mask] end
        local out = {}
        for bit_value, name in pairs(names) do
            if bit.band(mask, bit_value) ~= 0 then table.insert(out, name) end
        end
        return table.concat(out, ", ")
    end
end
