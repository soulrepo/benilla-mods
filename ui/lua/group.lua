-- ClassicAPI's group events, on 1.12's two roster signals, PARTY_MEMBERS_CHANGED and
-- RAID_ROSTER_UPDATE. This frame registers before any addon's, so what it fires at a signal goes
-- out ahead of the addons' own handling of that signal, as the DLL's observer runs before it.
--
-- GROUP_JOINED / GROUP_FORMED / GROUP_LEFT(category, partyGUID) (group/Membership.cpp): when the
-- player is in a group (a party or raid with members) and was not at the last signal, or the other
-- way round. category is LE_PARTY_CATEGORY_HOME, partyGUID always nil.
--
-- GROUP_ROSTER_UPDATE() (group/RosterUpdate.cpp): once in each frame a signal came, after them.

local GetNumRaidMembers, GetNumPartyMembers = GetNumRaidMembers, GetNumPartyMembers
local swap = __classicapi_in_group
local HOME = 1

-- The frame's flush, shown only while an update is owed.
local flush = CreateFrame("Frame")
flush:Hide()
flush:SetScript("OnUpdate", function()
    -- Hidden before the fire, so a change in a handler fires next frame.
    this:Hide()
    -- The event has no argument, and this handler's elapsed time is not one.
    arg1 = nil
    __classicapi_fire("GROUP_ROSTER_UPDATE")
end)

local f = CreateFrame("Frame")
f:RegisterEvent("PARTY_MEMBERS_CHANGED")
f:RegisterEvent("RAID_ROSTER_UPDATE")
f:SetScript("OnEvent", function()
    flush:Show()
    local now = GetNumRaidMembers() > 0 or GetNumPartyMembers() > 0
    if swap(now) == now then return end
    if now then
        __classicapi_fire("GROUP_JOINED", HOME, nil)
        __classicapi_fire("GROUP_FORMED", HOME, nil)
    else
        __classicapi_fire("GROUP_LEFT", HOME, nil)
    end
end)
