-- ClassicAPI's casts of every unit in view, Lua half: CLASSICAPI_CAST_RAW (app/casts.rs) kept as
-- a cast table by guid and fired as the later clients' UNIT_SPELLCAST_* events, once per unit
-- token that names the caster (unit, castGUID, spellID, spellName, rank).
-- UnitCastingInfo / UnitChannelInfo (and C_Spell's) read the table.

local casts = {}        -- guid -> { spell, startMs, endMs, channel, castID }
local serial = 0
local now_ms = function() return GetTime() * 1000 end

-- A real cast's id (spell/CastEvents.cpp MakeCastUID): the second in the low 23 bits, a counter of
-- the casts seen in that second above them.
local lastSec, perSec = 0, 0
local function cast_uid()
    local sec = time()
    if sec == lastSec then perSec = perSec + 1 else lastSec, perSec = sec, 0 end
    return perSec * 8388608 + math.mod(sec, 8388608)
end
-- A cast refused before it began counts on its own.
local refused = 0
local function refused_cast()
    refused = refused + 1
    return { castID = refused, type = 2 }
end
-- Cast-<type>-<server>-<instance>-<zone>-<spellID>-<castUID>, 1.12 knowing none of the middle three.
local function cast_guid(cast, spell)
    return string.format("Cast-%d-0-0-0-%d-%010X", cast.type or 3, spell, cast.castID)
end

-- Every token naming the caster, the engine's then the later clients' (nameplateN, bossN,
-- targettarget, focus, ...), in ClassicAPI's order (Unit::Identity::TokensForGUID).
local function each_token(guid, f)
    local tokens = { __classicapi_unit_tokens(guid) }
    for i = 1, table.getn(tokens) do f(tokens[i]) end
end

local function fire(event, guid, cast, spell)
    local name, rank = GetSpellInfo(spell)
    if not name then return end
    local castGUID = cast_guid(cast or { castID = cast_uid() }, spell)
    each_token(guid, function(t) __classicapi_fire(event, t, castGUID, spell, name, rank or "") end)
    __classicapi_guid_fire(event, guid, castGUID, spell, name, rank or "")
end

-- Incoming resurrections (unit/IncomingResurrection.cpp): a cast with a resurrect effect at a
-- unit is pending on that unit until the cast ends, one per caster; each change fires
-- INCOMING_RESURRECT_CHANGED to every token naming the target. Deviation: a corpse target is
-- not mapped to its owner.
local rez = {}   -- caster guid -> target guid
local function rez_changed(target)
    local tokens = { __classicapi_unit_tokens(target) }
    for i = 1, table.getn(tokens) do __classicapi_fire("INCOMING_RESURRECT_CHANGED", tokens[i]) end
    __classicapi_guid_fire("INCOMING_RESURRECT_CHANGED", target)
end
local function rez_end(caster)
    local target = rez[caster]
    if not target then return end
    rez[caster] = nil
    rez_changed(target)
end
UnitHasIncomingResurrection = function(unit)
    local guid = unit and UnitGUID(unit)
    if not guid then return false end
    for _, target in pairs(rez) do
        if target == guid then return true end
    end
    return false
end

local function stop(guid, how)
    local c = casts[guid]
    if not c then return end
    casts[guid] = nil
    rez_end(guid)
    if how then fire(how, guid, c, c.spell) end
    fire(c.channel and "UNIT_SPELLCAST_CHANNEL_STOP" or "UNIT_SPELLCAST_STOP", guid, c, c.spell)
end

local player_guid

-- UNIT_SPELLCAST_SENT(unit, target, castGUID, spellID, spellName, rank) for the player's own cast, ahead of the
-- events its castGUID goes on to (ClassicAPI's spell/CastEvents.cpp OnSend): `target` is the
-- token of the unit the spell went out at, "" for a cast at no unit. Deviation: upstream fires
-- it as CMSG_CAST_SPELL leaves; the app hands the Lua half only the server's answer, so it fires
-- from the cast's start or spell-go, with the target the answer names.
local function sent(guid, c, target)
    if guid ~= player_guid then return end
    local token = ""
    if target and target ~= "0x0000000000000000" then
        token = (UnitTokenFromGUID and UnitTokenFromGUID(target)) or ""
    end
    local name, rank = GetSpellInfo(c.spell)
    if not name then return end
    __classicapi_fire("UNIT_SPELLCAST_SENT", "player", token, cast_guid(c, c.spell), c.spell, name, rank or "")
end

-- UNIT_SPELLCAST_RETICLE_TARGET / _CLEAR (spell/CastEvents.cpp PollReticle): a spell waits for its
-- target to be picked; CLEAR when that ends with no cast (app/unitevents.rs). No cast exists yet,
-- so the castGUID is "".
function __classicapi_reticle(clear, spell)
    local name, rank = GetSpellInfo(spell)
    if not name then return end
    __classicapi_fire(clear and "UNIT_SPELLCAST_RETICLE_CLEAR" or "UNIT_SPELLCAST_RETICLE_TARGET", "player", "",
        spell, name, rank or "")
end

local listener

-- The player's channel SUCCEEDED, held from its spell-go until CHANNEL_START (spell/CastEvents.cpp
-- OnPlayerSucceeded / PollPlayer): upstream fires SENT, CHANNEL_START, SUCCEEDED on one castGUID,
-- and a held SUCCEEDED no CHANNEL_START claims within 500 ms fires on its own.
local held -- { spell, castID, atMs }

-- castID: the castGUID number to start with (the held one), else a new one. Only a cast's start
-- sends SENT; an instant channel's went out at its spell-go.
local function begin(guid, spell, ms, channel, target, castID)
    if not castID then serial = cast_uid() end
    local t = now_ms()
    local c = { spell = spell, startMs = t, endMs = t + ms, channel = channel, castID = castID or serial,
        target = (target and target ~= "0x0000000000000000") and target or nil }
    casts[guid] = c
    listener:Show()
    if not castID and not channel then sent(guid, c, target) end
    rez_end(guid)
    if c.target and __classicapi_spell_resurrects(spell) then
        rez[guid] = c.target
        rez_changed(c.target)
    end
    fire(channel and "UNIT_SPELLCAST_CHANNEL_START" or "UNIT_SPELLCAST_START", guid, c, spell)
end

listener = CreateFrame("Frame")
listener:Hide()
listener:RegisterEvent("CLASSICAPI_CAST_RAW")
listener:SetScript("OnEvent", function()
    if event ~= "CLASSICAPI_CAST_RAW" then return end
    local kind, guid, spell, ms, target = arg1, arg2, arg3, arg4, arg5
    player_guid = player_guid or UnitGUID("player")
    local c = casts[guid]
    if kind == "START" then
        if c then stop(guid) end
        begin(guid, spell, ms or 0, false, target)
    elseif kind == "GO" then
        if guid == player_guid and (ms or 0) > 0 and not (c and not c.channel and c.spell == spell) then
            -- My instant channel's spell-go: SENT now; SUCCEEDED once CHANNEL_START has fired
            -- on the same castGUID, or at once if that came first.
            if c and c.channel and c.spell == spell then
                fire("UNIT_SPELLCAST_SUCCEEDED", guid, c, spell)
            else
                serial = cast_uid()
                held = { spell = spell, castID = serial, atMs = now_ms() }
                sent(guid, held, target)
                listener:Show()
            end
            return
        end
        if c and not c.channel and c.spell == spell then
            casts[guid] = nil
            fire("UNIT_SPELLCAST_SUCCEEDED", guid, c, spell)
            fire("UNIT_SPELLCAST_STOP", guid, c, spell)
        elseif guid == player_guid then
            -- the player's instant cast: its own castGUID, named by SENT first
            serial = cast_uid()
            local cast = { spell = spell, castID = serial }
            sent(guid, cast, target)
            fire("UNIT_SPELLCAST_SUCCEEDED", guid, cast, spell)
        elseif (ms or 0) > 0 then
            -- Another unit's instant channel starts at its spell-go: CHANNEL_START, then
            -- SUCCEEDED on the channel's castGUID (spell/CastEvents.cpp PollRemote).
            if c then stop(guid) end
            serial = cast_uid()
            begin(guid, spell, ms, true, target, serial)
            fire("UNIT_SPELLCAST_SUCCEEDED", guid, casts[guid], spell)
            return
        else
            fire("UNIT_SPELLCAST_SUCCEEDED", guid, nil, spell)
        end
        -- another unit's cast-time channel goes on from its cast; ours comes as CHANNEL_START
        if (ms or 0) > 0 and guid ~= player_guid then
            if casts[guid] then stop(guid) end
            begin(guid, spell, ms, true, target)
        end
    elseif kind == "FAILED" then
        if c and (spell == 0 or c.spell == spell) then
            stop(guid, c.channel and nil or "UNIT_SPELLCAST_INTERRUPTED")
        end
    elseif kind == "REFUSED" then
        -- My refused cast (spell/CastEvents.cpp SpellFailed_h): Auto Shot's ramp is left out;
        -- CHARMED, DONT_REPORT and SPELL_IN_PROGRESS are FAILED_QUIET; INTERRUPTED and
        -- INTERRUPTED_COMBAT are INTERRUPTED, every other reason FAILED. The cast in progress
        -- reports on its castGUID, then stops; an attempt that never began takes a new one.
        local reason = ms or 0
        if spell == 75 then return end
        if reason == 0x14 or reason == 0x17 or reason == 0x61 then
            fire("UNIT_SPELLCAST_FAILED_QUIET", guid, refused_cast(), spell)
            return
        end
        local how = (reason == 0x23 or reason == 0x24) and "UNIT_SPELLCAST_INTERRUPTED" or "UNIT_SPELLCAST_FAILED"
        if c and c.spell == spell then
            if c.channel then stop(guid) else stop(guid, how) end
            return
        end
        fire(how, guid, refused_cast(), spell)
    elseif kind == "CHANNEL_START" then
        if c then stop(guid) end
        local h = held and held.spell == spell and held or nil
        held = nil
        begin(guid, spell, ms or 0, true, nil, h and h.castID)
        if h then fire("UNIT_SPELLCAST_SUCCEEDED", guid, casts[guid], spell) end
    elseif kind == "CHANNEL_UPDATE" then
        if c and c.channel then
            if (ms or 0) <= 0 then
                stop(guid)
            else
                c.endMs = now_ms() + ms
                fire("UNIT_SPELLCAST_CHANNEL_UPDATE", guid, c, c.spell)
            end
        end
    elseif kind == "DELAYED" then
        if c and not c.channel then
            c.endMs = c.endMs + (ms or 0)
            c.delayMs = (c.delayMs or 0) + (ms or 0)
            fire("UNIT_SPELLCAST_DELAYED", guid, c, c.spell)
        end
    end
end)

-- A cast whose end passed without a spell-go (a missed packet, a channel run out) is let go.
listener:SetScript("OnUpdate", function()
    local t = now_ms()
    local any = held ~= nil
    if held and t - held.atMs >= 500 then
        local h = held
        held = nil
        any = false
        fire("UNIT_SPELLCAST_SUCCEEDED", player_guid, h, h.spell)
    end
    for guid, c in pairs(casts) do
        if t > c.endMs + (c.channel and 250 or 1500) then
            stop(guid)
        else
            any = true
        end
    end
    if not any and next(casts) == nil then
        listener:Hide()
    end
end)

-- notInterruptible (spell/Interruptible.cpp), relative to me: can none of my interrupts or
-- silences stop this cast? My capability is the schools of my spellbook's interrupt and silence
-- effects (one trigger hop followed), recomputed when the book changes. A cast is not
-- interruptible when its PreventionType is not silence, or when the caster's auras strip every
-- school I could stop it with; with no interrupt or silence known, never.
local cap_i, cap_s
local function capability()
    if cap_i then return cap_i, cap_s end
    cap_i, cap_s = 0, 0
    local i = 1
    while true do
        local name, rank = GetSpellName(i, "spell")
        if not name then break end
        local id = __nampower_id and __nampower_id(name, rank or "")
        if id then
            local a, b = __classicapi_spell_stops(id)
            cap_i, cap_s = bit.bor(cap_i, a), bit.bor(cap_s, b)
        end
        i = i + 1
    end
    return cap_i, cap_s
end

local function not_interruptible(guid, spell)
    local ci, cs = capability()
    if ci == 0 and cs == 0 then return false end
    if __classicapi_prevention(spell) ~= 1 then return true end
    for _, filter in ipairs({ "HELPFUL", "HARMFUL" }) do
        local n = 1
        while ci ~= 0 or cs ~= 0 do
            local a = C_UnitAuras.GetAuraDataByIndex(guid, n, filter)
            if not a then break end
            if a.spellId then ci, cs = __classicapi_cast_strip(a.spellId, ci, cs) end
            n = n + 1
        end
    end
    return ci == 0 and cs == 0
end

local function info(unit, channel)
    if not unit then return nil end
    local guid = UnitGUID(unit)
    local c = guid and casts[guid]
    if not c or (c.channel and true or false) ~= channel then return nil end
    local name = C_Spell.GetSpellName(c.spell) or ""
    local icon = C_Spell.GetSpellTexture(c.spell)
    local ni = not_interruptible(guid, c.spell)
    if channel then
        return name, name, icon, c.startMs, c.endMs, false, ni, c.spell
    end
    return name, name, icon, c.startMs, c.endMs, false, cast_guid(c, c.spell), ni, c.spell,
        nil, c.delayMs or 0
end

-- UNIT_SPELLCAST_INTERRUPTIBLE / _NOT_INTERRUPTIBLE (spell/Cast.cpp PollInterruptible): the
-- target's and the focus's cast answered frame to frame; a flip within one cast fires, once per
-- token naming the caster. A new cast only sets the baseline.
do
    local watch = { {}, {} }
    local w = CreateFrame("Frame")
    w:RegisterEvent("SPELLS_CHANGED")
    w:RegisterEvent("LEARNED_SPELL_IN_TAB")
    w:SetScript("OnEvent", function() cap_i = nil end)
    w:SetScript("OnUpdate", function()
        local target = UnitGUID("target")
        local focus = UnitExists("focus") and UnitGUID("focus") or nil
        local guids = { target, focus ~= target and focus or nil }
        for i = 1, 2 do
            local guid, o = guids[i], watch[i]
            local c = guid and casts[guid]
            if not c then
                watch[i] = {}
            else
                local ni = not_interruptible(guid, c.spell)
                if o.guid == guid and o.id == c.castID and o.ni ~= ni then
                    each_token(guid, function(t)
                        __classicapi_fire(ni and "UNIT_SPELLCAST_NOT_INTERRUPTIBLE" or "UNIT_SPELLCAST_INTERRUPTIBLE", t)
                    end)
                    __classicapi_guid_fire(ni and "UNIT_SPELLCAST_NOT_INTERRUPTIBLE" or "UNIT_SPELLCAST_INTERRUPTIBLE", guid)
                end
                watch[i] = { guid = guid, id = c.castID, ni = ni }
            end
        end
    end)
end

C_Spell.UnitCastingInfo = function(unit) return info(unit, false) end
C_Spell.UnitChannelInfo = function(unit) return info(unit, true) end
UnitCastingInfo = UnitCastingInfo or C_Spell.UnitCastingInfo
UnitChannelInfo = UnitChannelInfo or C_Spell.UnitChannelInfo
CastingInfo = CastingInfo or function() return info("player", false) end
ChannelInfo = ChannelInfo or function() return info("player", true) end
C_Spell.CastingInfo = C_Spell.CastingInfo or CastingInfo
C_Spell.ChannelInfo = C_Spell.ChannelInfo or ChannelInfo

-- The unit a cast or channel goes at: UnitSpellTargetName / UnitSpellTargetClass /
-- UnitShouldDisplaySpellTargetName / PlayerIsSpellTarget.
local function target_of(unit)
    local guid = unit and UnitGUID(unit)
    local c = guid and casts[guid]
    if not c or not c.target or c.target == guid then return nil end
    return c.target
end
function UnitSpellTargetName(unit)
    local t = target_of(unit)
    return t and UnitName(t) or nil
end
function UnitSpellTargetClass(unit)
    local t = target_of(unit)
    if not t or not UnitIsPlayer(t) then return nil end
    local _, class = UnitClass(t)
    return class
end
function UnitShouldDisplaySpellTargetName(unit) return target_of(unit) ~= nil end
function PlayerIsSpellTarget(unit)
    local t = target_of(unit)
    return t ~= nil and t == UnitGUID("player")
end
