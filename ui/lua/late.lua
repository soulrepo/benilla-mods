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

-- The spell activation overlay (spell/ActivationOverlay.cpp): 4.3.4's proc alerts and button
-- glows from 1.12's sources. The engine's reactive list (AttributesEx4 0x200: Overpower, Revenge,
-- Execute, ...) glows every book spell with a usable entry's name; two aura rows show art, and
-- Shadow Trance glows the warlock spells with family flag 0x1 (Shadow Bolt). Recomputed at the
-- usable refresh, the player's aura changes and a book change; on entering the world, HIDE with no
-- spell, SHOW again for each active row, then the glows reconciled.
do
    local ROWS = {
        { id = 17941, texture = "Textures\\SpellActivationOverlays\\Nightfall", mask = 1 },
        { id = 16870, texture = "Textures\\SpellActivationOverlays\\Natures_Grace", mask = 0 },
    }
    local LEFT_RIGHT = 9
    local shown, glowing, glow_set = {}, {}, {}
    local function active_rows()
        local on = {}
        local n = 1
        while true do
            local a = C_UnitAuras.GetAuraDataByIndex("player", n, "HELPFUL")
            if not a then break end
            for i = 1, table.getn(ROWS) do
                if a.spellId == ROWS[i].id then on[i] = true end
            end
            n = n + 1
        end
        return on
    end
    local function targets(on)
        local names, masks = {}, {}
        for _, id in ipairs({ __classicapi_reactive_usable() }) do
            local name = C_Spell.GetSpellName(id)
            if name then names[name] = true end
        end
        for i = 1, table.getn(ROWS) do
            if on[i] and ROWS[i].mask ~= 0 then
                table.insert(masks, { __classicapi_spell_family(ROWS[i].id) or 0, ROWS[i].mask })
            end
        end
        local out, seen = {}, {}
        local i = 1
        while true do
            local name, rank = GetSpellName(i, "spell")
            if not name then break end
            local id = __nampower_id and __nampower_id(name, rank or "")
            if id and not seen[id] then
                local glow = names[name] or false
                for _, m in ipairs(masks) do
                    glow = glow or __classicapi_fits_family(id, m[1], m[2], 0)
                end
                if glow then seen[id] = true; table.insert(out, id) end
            end
            i = i + 1
        end
        table.sort(out)
        return out
    end
    local function step(enter)
        local on = active_rows()
        if enter then
            __classicapi_fire("SPELL_ACTIVATION_OVERLAY_HIDE")
            shown = {}
        end
        for i = 1, table.getn(ROWS) do
            local r = ROWS[i]
            if on[i] and not shown[i] then
                __classicapi_fire("SPELL_ACTIVATION_OVERLAY_SHOW", r.id, r.texture, LEFT_RIGHT, 1, 255, 255, 255)
            elseif not on[i] and shown[i] then
                __classicapi_fire("SPELL_ACTIVATION_OVERLAY_HIDE", r.id)
            end
        end
        shown = on
        local was = glow_set
        glowing = targets(on)
        glow_set = {}
        for _, id in ipairs(glowing) do glow_set[id] = true end
        local stopped = {}
        for id in pairs(was) do if not glow_set[id] then table.insert(stopped, id) end end
        table.sort(stopped)
        for _, id in ipairs(stopped) do __classicapi_fire("SPELL_ACTIVATION_OVERLAY_GLOW_HIDE", id) end
        for _, id in ipairs(glowing) do
            if not was[id] then __classicapi_fire("SPELL_ACTIVATION_OVERLAY_GLOW_SHOW", id) end
        end
    end
    local busy, again, again_enter = false, false, false
    local function reconcile(enter)
        if busy then again = true; again_enter = again_enter or enter; return end
        busy = true
        step(enter)
        while again do
            local e = again_enter
            again, again_enter = false, false
            step(e)
        end
        busy = false
    end
    IsSpellOverlayed = function(id) return glow_set[tonumber(id) or 0] == true end
    C_SpellActivationOverlay = C_SpellActivationOverlay or {}
    C_SpellActivationOverlay.IsSpellOverlayed = IsSpellOverlayed
    local f = CreateFrame("Frame")
    f:RegisterEvent("SPELL_UPDATE_USABLE")
    f:RegisterEvent("UNIT_AURA")
    f:RegisterEvent("SPELLS_CHANGED")
    f:RegisterEvent("PLAYER_ENTERING_WORLD")
    f:SetScript("OnEvent", function()
        if event == "UNIT_AURA" and arg1 ~= "player" then return end
        reconcile(event == "PLAYER_ENTERING_WORLD")
    end)
end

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
-- UnitHasIncomingResurrection(unit) is casts.lua's.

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
        local name = UnitName(u)
        local e = name and cache[name]
        -- These never change. A player out of view has no race, and reads as male.
        if e and e[2] and (e[4] or not UnitIsVisible(u)) then return end
        if not (UnitExists(u) and UnitIsPlayer(u)) then return end
        local lc, c = UnitClass(u)
        local lr, r = UnitRace(u)
        put(name, lc, c, lr, r, UnitSex(u))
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
            for i = 1, GetNumRaidMembers() or 0 do unit("raid" .. i) end
        elseif event == "GUILD_ROSTER_UPDATE" then
            for i = 1, GetNumGuildMembers(true) or 0 do
                local name, _, _, _, locClass = GetGuildRosterInfo(i)
                -- A row with no name is the guild's record not landed yet: each row read then signals
                -- GUILD_ROSTER_UPDATE once more when it lands, so stop at the first.
                if not name then break end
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

-- C_SwingTimer: PLAYER_SWING comes from the combat log (combatlog.lua). The range check is
-- combat/SwingRange.cpp's: nil with no weapon for the swing type, no target or one I cannot
-- attack; melee by the server's 2D reach (UnitXP's meleeAutoAttack meter), ranged by the range of
-- the attack the ranged weapon makes. PLAYER_SWING_RANGE_UPDATE(swingType, isInRange,
-- checksRange) fires when an enabled type's answer changes, polled each frame.
C_SwingTimer = C_SwingTimer or {}
do
    local SUBCLASS_PROBE = { Wands = { 5019 }, Bows = { 75, 2480 }, Guns = { 75, 7918 },
        Crossbows = { 75, 7919 }, Thrown = { 2764 } }
    local function ranged_probe()
        local link = GetInventoryItemLink("player", 18)
        local id = link and tonumber(string.match(link, "item:(%d+)"))
        if not id then return nil end
        local _, _, _, _, _, _, sub = GetItemInfo(id)
        local probes = sub and SUBCLASS_PROBE[sub]
        if not probes then return nil end
        for i = 1, table.getn(probes) do
            if IsSpellKnown and IsSpellKnown(probes[i]) then return probes[i] end
        end
        return probes[table.getn(probes)]
    end
    local function evaluate(kind)
        if kind == 2 then
            local speed = UnitRangedDamage("player")
            if not speed or speed <= 0 then return nil end
        else
            local mh, oh = UnitAttackSpeed("player")
            if (kind == 0 and not mh) or (kind == 1 and not oh) then return nil end
        end
        if not UnitExists("target") or not UnitCanAttack("player", "target") then return nil end
        if kind ~= 2 then
            local d = __unitxp_distance and __unitxp_distance("player", "target", "meleeAutoAttack")
            if not d then return nil end
            return d <= 0
        end
        local probe = ranged_probe()
        if not probe or not IsSpellInRange then return nil end
        local ok, r = pcall(IsSpellInRange, probe, "target")
        if not ok or r == nil then return nil end
        return r == 1 or r == true
    end
    local enabled, last = {}, {}
    C_SwingTimer.EnableRangeCheck = function(kind, enable)
        if type(kind) ~= "number" then error("Usage: C_SwingTimer.EnableRangeCheck(swingType, enable)", 2) end
        if kind < 0 or kind > 2 then return end
        enabled[kind] = enable and true or nil
        if enable then last[kind] = evaluate(kind) else last[kind] = nil end
    end
    C_SwingTimer.IsTargetWithinSwingRange = function(kind)
        if type(kind) ~= "number" or kind < 0 or kind > 2 then return nil end
        return evaluate(kind)
    end
    local f = CreateFrame("Frame")
    f:SetScript("OnUpdate", function()
        for kind = 0, 2 do
            if enabled[kind] then
                local now = evaluate(kind)
                if now ~= last[kind] then
                    last[kind] = now
                    __classicapi_fire("PLAYER_SWING_RANGE_UPDATE", kind, now, now ~= nil)
                end
            end
        end
    end)
end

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

-- PLAYER_IN_COMBAT_CHANGED(inCombat) (unit/InCombatChanged.cpp): beside PLAYER_REGEN_DISABLED
-- and _ENABLED.
do
    local f = CreateFrame("Frame")
    f:RegisterEvent("PLAYER_REGEN_DISABLED")
    f:RegisterEvent("PLAYER_REGEN_ENABLED")
    f:SetScript("OnEvent", function()
        __classicapi_fire("PLAYER_IN_COMBAT_CHANGED", event == "PLAYER_REGEN_DISABLED")
    end)
end

-- UPDATE_SHAPESHIFT_FORM (unit/ShapeshiftForm.cpp): once the bonus bar is updated, when my form
-- byte differs from the one last reported.
do
    local last
    local f = CreateFrame("Frame")
    f:RegisterEvent("UPDATE_BONUS_ACTIONBAR")
    f:RegisterEvent("UPDATE_SHAPESHIFT_FORMS")
    f:RegisterEvent("PLAYER_ENTERING_WORLD")
    f:SetScript("OnEvent", function()
        local form = GetShapeshiftFormID()
        if event == "PLAYER_ENTERING_WORLD" and last == nil then last = form return end
        if form ~= last then
            last = form
            __classicapi_fire("UPDATE_SHAPESHIFT_FORM")
        end
    end)
end

-- MODIFIER_STATE_CHANGED(key, down) (input/Modifier.cpp): the held side keys compared each frame,
-- one event per key that changed, LSHIFT to RALT, down 1 or 0.
do
    local NAMES = { "LSHIFT", "RSHIFT", "LCTRL", "RCTRL", "LALT", "RALT" }
    local reported = 0
    local f = CreateFrame("Frame")
    f:SetScript("OnUpdate", function()
        local held = __classicapi_keys() or 0
        if held == reported then return end
        local changed = bit.bxor(held, reported)
        reported = held
        for b = 0, 5 do
            local m = bit.lshift(1, b)
            if bit.band(changed, m) ~= 0 then
                __classicapi_fire("MODIFIER_STATE_CHANGED", NAMES[b + 1], bit.band(held, m) ~= 0 and 1 or 0)
            end
        end
    end)
end
