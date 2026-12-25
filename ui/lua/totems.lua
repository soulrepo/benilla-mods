-- GetTotemInfo(slot) / TargetTotem(slot) / GetTotemTimeLeft(slot): the player's totems, one per
-- slot (1 fire, 2 earth, 3 water, 4 air), from CLASSICAPI_TOTEM (app/totems.rs). A totem leaves
-- its slot when its time runs out, a new totem of the slot replaces it, or its creature dies.

local totems = {}   -- slot -> { spell, name, icon, start, duration }

local f = CreateFrame("Frame")
f:Hide()
f:RegisterEvent("CLASSICAPI_TOTEM")
f:RegisterEvent("PLAYER_ENTERING_WORLD")
f:SetScript("OnEvent", function()
    if event == "CLASSICAPI_TOTEM" then
        local name, _, icon = GetSpellInfo(arg2)
        totems[arg1] = { spell = arg2, name = name or "", icon = icon or "", start = GetTime(),
            duration = (arg3 or 0) / 1000, seen = false }
        f:Show()
        __classicapi_fire("PLAYER_TOTEM_UPDATE", arg1)
    else
        totems = {}
        f:Hide()
    end
end)
f:SetScript("OnUpdate", function()
    local any = false
    for slot, t in pairs(totems) do
        local guid = __classicapi_totem_guid(slot)
        if guid then t.seen = true end
        local expired = t.duration > 0 and GetTime() > t.start + t.duration
        local died = t.seen and not guid
        if expired or died then
            totems[slot] = nil
            __classicapi_fire("PLAYER_TOTEM_UPDATE", slot)
        else
            any = true
        end
    end
    if not any then f:Hide() end
end)

local function check(slot)
    slot = tonumber(slot)
    if not slot then error("Usage: GetTotemInfo(slot)", 3) end
    slot = slot < 0 and math.ceil(slot) or math.floor(slot)
    if slot < 1 or slot > 4 then error("Totem slot must be in range of 1 to 4", 3) end
    return slot
end

-- The Fire, Earth, Water and Air Totem items.
local TOOLS = { 5176, 5175, 5177, 5178 }

function GetTotemInfo(slot)
    slot = check(slot)
    local t = totems[slot]
    -- An empty slot answers whether its totem tool is carried.
    if not t then
        return (GetItemCount(TOOLS[slot]) or 0) > 0, "", 0, 0, "", 1, 0
    end
    -- The name is the creature's, nil until it is seen.
    local guid = __classicapi_totem_guid(slot)
    return true, guid and UnitName(guid) or nil, math.floor(t.start), math.floor(t.duration), t.icon, 1, t.spell
end

-- The start and duration, unrounded, for GetTotemDuration.
function __classicapi_totem_span(slot)
    local t = totems[slot]
    if t then return t.start, t.duration end
end

function GetTotemTimeLeft(slot)
    local t = totems[check(slot)]
    if not t or t.duration <= 0 then return 0 end
    return math.max(0, t.start + t.duration - GetTime())
end

function TargetTotem(slot)
    local guid = __classicapi_totem_guid(check(slot))
    if guid then TargetUnit(guid) end
end
