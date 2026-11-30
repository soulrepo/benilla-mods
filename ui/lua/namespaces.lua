-- The later clients' namespace tables, made before the files that fill them, and small globals
-- grom's helper files assume. Lua 5.0.
for _, name in ipairs({ "C_Item", "C_Container", "C_ClassColor", "C_PlayerInfo", "C_ActionBar",
    "PlayerUtil", "C_Spell", "C_UnitAuras", "C_NamePlate", "C_LossOfControl", "C_AddOns",
    "C_CVar", "C_ChatInfo", "C_FriendList", "C_QuestLog", "C_SpellBook", "C_Texture", "C_Sound" }) do
    if getglobal(name) == nil then setglobal(name, {}) end
end

function IsInRaid() return (GetNumRaidMembers() or 0) > 0 end
function IsInGroup() return IsInRaid() or (GetNumPartyMembers() or 0) > 0 end

function RunNextFrame(f) C_Timer.After(0, f) end

-- GetPhysicalScreenSize() -> the window's pixel size, from gxResolution ("2560x1440").
function GetPhysicalScreenSize()
    local res = GetCVar and GetCVar("gxResolution") or ""
    local _, _, w, h = string.find(res or "", "(%d+)x(%d+)")
    if w then return tonumber(w), tonumber(h) end
    return 1024, 768
end

-- Later clients' GlobalStrings the addons print.
RELOADUI = RELOADUI or "Reload UI"

-- C_FriendList over 1.12's friends and who list.
C_FriendList.GetNumOnlineFriends = C_FriendList.GetNumOnlineFriends or function()
    local online = 0
    for i = 1, GetNumFriends() do
        local _, _, _, _, connected = GetFriendInfo(i)
        if connected then online = online + 1 end
    end
    return online
end
C_FriendList.GetFriendInfoByIndex = C_FriendList.GetFriendInfoByIndex or function(i)
    local name, level, class, area, connected, status = GetFriendInfo(i)
    if not name then return nil end
    return { name = name, level = level, className = class, area = area,
        connected = connected and true or false, afk = status == CHAT_FLAG_AFK, dnd = status == CHAT_FLAG_DND }
end
C_FriendList.GetFriendInfo = C_FriendList.GetFriendInfo or function(name)
    for i = 1, GetNumFriends() do
        local info = C_FriendList.GetFriendInfoByIndex(i)
        if info and info.name == name then return info end
    end
end
C_FriendList.GetNumWhoResults = C_FriendList.GetNumWhoResults or function() return GetNumWhoResults() end
C_FriendList.GetWhoInfo = C_FriendList.GetWhoInfo or function(i)
    local name, guild, level, race, class, zone = GetWhoInfo(i)
    if not name then return nil end
    return { fullName = name, fullGuildName = guild, level = level, raceStr = race, classStr = class, area = zone }
end
C_FriendList.SetFriendNotes = C_FriendList.SetFriendNotes or function() end

-- C_Container.GetContainerItemID(bag, slot): the item id out of the slot's link.
C_Container.GetContainerItemID = C_Container.GetContainerItemID or function(bag, slot)
    local link = GetContainerItemLink(bag, slot)
    if not link then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id)
end

-- C_Item.GetItemName(item) / GetItemIconByID / GetItemQualityByID over 1.12's GetItemInfo.
local function item_id(item)
    if type(item) == "number" then return item end
    if type(item) == "string" then
        local _, _, id = string.find(item, "item:(%d+)")
        return tonumber(id or item)
    end
end
C_Item.GetItemName = C_Item.GetItemName or function(item)
    local id = item_id(item)
    return id and (GetItemInfo(id))
end
C_Item.GetItemQualityByID = C_Item.GetItemQualityByID or function(item)
    local id = item_id(item)
    if not id then return nil end
    local _, _, quality = GetItemInfo(id)
    return quality
end
C_Item.GetItemIconByID = C_Item.GetItemIconByID or function(item)
    local id = item_id(item)
    if not id then return nil end
    local _, _, _, _, _, _, _, _, icon = GetItemInfo(id)
    return icon
end

-- CreateFrame("EventFrame", ...): a later client's plain frame for event handling.
do
    local stock = CreateFrame
    function CreateFrame(kind, ...)
        if kind == "EventFrame" then kind = "Frame" end
        return stock(kind, unpack(arg))
    end
end

-- CLASSIC_API_VERSION: the DLL's version, packed X*10000 + Y*100 + Z; addons gate on it (pfUI
-- shows "ClassicAPI isn't loaded" without it). The version this mod ports, mod.toml's.
CLASSIC_API_VERSION = CLASSIC_API_VERSION or 12309

-- GetInventoryItemID(unit, slot): the item id out of the slot's link.
GetInventoryItemID = GetInventoryItemID or function(unit, slot)
    local link = GetInventoryItemLink(unit, slot)
    if not link then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id)
end

-- C_AddOns over 1.12's AddOn API.
C_AddOns.IsAddOnLoaded = C_AddOns.IsAddOnLoaded or function(a) return IsAddOnLoaded(a) and true or false end
C_AddOns.GetAddOnMetadata = C_AddOns.GetAddOnMetadata or GetAddOnMetadata
C_AddOns.GetNumAddOns = C_AddOns.GetNumAddOns or GetNumAddOns
C_AddOns.GetAddOnInfo = C_AddOns.GetAddOnInfo or GetAddOnInfo
C_AddOns.LoadAddOn = C_AddOns.LoadAddOn or LoadAddOn
C_AddOns.EnableAddOn = C_AddOns.EnableAddOn or EnableAddOn
C_AddOns.DisableAddOn = C_AddOns.DisableAddOn or DisableAddOn
C_AddOns.IsAddOnLoadOnDemand = C_AddOns.IsAddOnLoadOnDemand or IsAddOnLoadOnDemand
