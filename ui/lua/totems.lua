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
    if not slot or slot < 1 or slot > 4 then error("Usage: GetTotemInfo(slot)", 3) end
    return slot
end

function GetTotemInfo(slot)
    local t = totems[check(slot)]
    if not t then return false, "", 0, 0, "" end
    return true, t.name, t.start, t.duration, t.icon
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
