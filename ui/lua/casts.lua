-- ClassicAPI's casts of every unit in view, Lua half: CLASSICAPI_CAST_RAW (app/casts.rs) kept as
-- a cast table by guid and fired as the later clients' UNIT_SPELLCAST_* events, once per unit
-- token that names the caster (arg1 unit, arg2 castGUID, arg3 spellID).
-- UnitCastingInfo / UnitChannelInfo (and C_Spell's) read the table.

local casts = {}        -- guid -> { spell, startMs, endMs, channel, castID }
local serial = 0
local now_ms = function() return GetTime() * 1000 end

local BASE_TOKENS = { "player", "target", "focus", "pet", "mouseover", "targettarget",
    "party1", "party2", "party3", "party4" }

local function each_token(guid, f)
    for _, t in ipairs(BASE_TOKENS) do
        if UnitExists(t) and UnitGUID(t) == guid then f(t) end
    end
    local n = GetNumRaidMembers and GetNumRaidMembers() or 0
    for k = 1, n do
        local t = "raid" .. k
        if UnitGUID(t) == guid then f(t) end
    end
end

local function fire(event, guid, cast, spell)
    local castGUID = cast and ("Cast-" .. cast.castID) or ""
    each_token(guid, function(t) __classicapi_fire(event, t, castGUID, spell) end)
end

local function stop(guid, how)
    local c = casts[guid]
    if not c then return end
    casts[guid] = nil
    if how then fire(how, guid, c, c.spell) end
    fire(c.channel and "UNIT_SPELLCAST_CHANNEL_STOP" or "UNIT_SPELLCAST_STOP", guid, c, c.spell)
end

local player_guid

-- UNIT_SPELLCAST_SENT(unit, target, castGUID, spellID) for the player's own cast, ahead of the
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
    __classicapi_fire("UNIT_SPELLCAST_SENT", "player", token, "Cast-" .. c.castID, c.spell)
end

local listener

local function begin(guid, spell, ms, channel, target)
    serial = serial + 1
    local t = now_ms()
    local c = { spell = spell, startMs = t, endMs = t + ms, channel = channel, castID = serial,
        target = (target and target ~= "0x0000000000000000") and target or nil }
    casts[guid] = c
    listener:Show()
    if not channel then sent(guid, c, target) end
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
        if c and not c.channel and c.spell == spell then
            casts[guid] = nil
            fire("UNIT_SPELLCAST_SUCCEEDED", guid, c, spell)
            fire("UNIT_SPELLCAST_STOP", guid, c, spell)
        elseif guid == player_guid then
            -- the player's instant cast: its own castGUID, named by SENT first
            serial = serial + 1
            local cast = { spell = spell, castID = serial }
            sent(guid, cast, target)
            fire("UNIT_SPELLCAST_SUCCEEDED", guid, cast, spell)
        else
            fire("UNIT_SPELLCAST_SUCCEEDED", guid, nil, spell)
        end
        -- another unit's channel starts at its spell-go; ours comes as CHANNEL_START
        if (ms or 0) > 0 and guid ~= player_guid then
            if casts[guid] then stop(guid) end
            begin(guid, spell, ms, true, target)
        end
    elseif kind == "FAILED" then
        if c and (spell == 0 or c.spell == spell) then
            stop(guid, c.channel and nil or "UNIT_SPELLCAST_INTERRUPTED")
        end
    elseif kind == "CHANNEL_START" then
        if c then stop(guid) end
        begin(guid, spell, ms or 0, true)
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
    local any = false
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

local function info(unit, channel)
    if not unit then return nil end
    local guid = UnitGUID(unit)
    local c = guid and casts[guid]
    if not c or (c.channel and true or false) ~= channel then return nil end
    local name = C_Spell.GetSpellName(c.spell) or ""
    local icon = C_Spell.GetSpellTexture(c.spell)
    if channel then
        return name, name, icon, c.startMs, c.endMs, false, false, c.spell
    end
    return name, name, icon, c.startMs, c.endMs, false, "Cast-" .. c.castID, false, c.spell,
        nil, c.delayMs or 0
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
