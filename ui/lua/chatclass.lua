-- Class-coloured names in chat (the later clients' SetChatColorNameByClass, the Social page's
-- "Show Class Color" rows): a sender's name in a chat type with colorNameByClass on is drawn in
-- its class colour, when the class is known. Classes are learned from the units the client sees
-- (group, target, mouseover, guild roster, /who), and the per-type switches are kept in the
-- octoChatClassColors CVar (a comma list), as 1.12 has no chat-cache for them.

__classicapi_register_cvar("octoChatClassColors", "")

local classes = {}   -- name -> class file name
-- Localized class name -> file name, for the guild roster and /who, which give the former.
local fileOf = { Warrior = "WARRIOR", Mage = "MAGE", Rogue = "ROGUE", Druid = "DRUID", Hunter = "HUNTER",
    Shaman = "SHAMAN", Priest = "PRIEST", Warlock = "WARLOCK", Paladin = "PALADIN" }
for k, v in pairs(LOCALIZED_CLASS_NAMES_MALE or {}) do fileOf[v] = k end
for k, v in pairs(LOCALIZED_CLASS_NAMES_FEMALE or {}) do fileOf[v] = k end
local learned = {}   -- name -> true once a unit gave both names of its class
local function learn(unit)
    local name = UnitName(unit)
    if name and learned[name] then return end
    if UnitExists(unit) and UnitIsPlayer(unit) then
        local loc, class = UnitClass(unit)
        if name and class then classes[name] = class end
        if loc and class then
            fileOf[loc] = class
            if name and name ~= UNKNOWN then learned[name] = true end
        end
    end
end

local on = {}
local function save()
    local list = {}
    for chatType, v in pairs(on) do if v then table.insert(list, chatType) end end
    table.sort(list)
    SetCVar("octoChatClassColors", table.concat(list, ","))
end
local function load()
    on = {}
    for chatType in string.gfind(GetCVar("octoChatClassColors") or "", "[^,]+") do on[chatType] = true end
    if ChatTypeInfo then
        local types = {}
        for chatType, info in pairs(ChatTypeInfo) do
            info.colorNameByClass = on[chatType] or false
            table.insert(types, chatType)
        end
        -- As the chat settings load, for every chat type (chat/ColorNameByClass.cpp).
        table.sort(types)
        for _, chatType in ipairs(types) do
            __classicapi_fire("UPDATE_CHAT_COLOR_NAME_BY_CLASS", chatType, on[chatType] or false)
        end
    end
end

-- The event for a chat type the client knows, under the name as it was given.
function SetChatColorNameByClass(chatType, value)
    if type(chatType) ~= "string" and type(chatType) ~= "number" then
        error("Usage: SetChatColorNameByClass(chatType, colorNameByClass)", 2)
    end
    local given = tostring(chatType)
    chatType = string.upper(given)
    local info = ChatTypeInfo and ChatTypeInfo[chatType]
    if not info then return end
    on[chatType] = value and value ~= 0 and true or false
    info.colorNameByClass = on[chatType]
    save()
    __classicapi_fire("UPDATE_CHAT_COLOR_NAME_BY_CLASS", given, on[chatType])
end
function GetChatColorNameByClass(chatType) return on[chatType] or false end

local function colour_of(class)
    local c = (CUSTOM_CLASS_COLORS and CUSTOM_CLASS_COLORS[class]) or (RAID_CLASS_COLORS and RAID_CLASS_COLORS[class])
    if not c then return nil end
    return string.format("%02x%02x%02x", c.r * 255, c.g * 255, c.b * 255)
end

-- The chat type the message being added belongs to, set around ChatFrame_OnEvent.
local current
local function paint(text)
    if not current or not on[current] or type(text) ~= "string" then return text end
    return (string.gsub(text, "|Hplayer:([^|:]+)([^|]*)|h%[([^%]]+)%]|h", function(name, rest, shown)
        local class = classes[name]
        local hex = class and colour_of(class)
        if not hex or string.find(shown, "|c", 1, true) then return nil end
        return "|Hplayer:" .. name .. rest .. "|h[|cff" .. hex .. shown .. "|r]|h"
    end))
end

local hooked = {}
local function hook_frame(frame)
    if not frame or hooked[frame] or not frame.AddMessage then return end
    hooked[frame] = true
    local add = frame.AddMessage
    frame.AddMessage = function(self, text, a, b, c, d, e)
        return add(self, paint(text), a, b, c, d, e)
    end
end

local watcher = CreateFrame("Frame")
for _, ev in ipairs({ "VARIABLES_LOADED", "PLAYER_ENTERING_WORLD", "PARTY_MEMBERS_CHANGED",
        "RAID_ROSTER_UPDATE", "PLAYER_TARGET_CHANGED", "UPDATE_MOUSEOVER_UNIT", "GUILD_ROSTER_UPDATE",
        "WHO_LIST_UPDATE" }) do
    watcher:RegisterEvent(ev)
end
watcher:SetScript("OnEvent", function()
    if event == "VARIABLES_LOADED" then
        load()
        local stock = ChatFrame_OnEvent
        if stock then
            ChatFrame_OnEvent = function(ev)
                local saved = current
                if type(ev) == "string" and string.sub(ev, 1, 9) == "CHAT_MSG_" then
                    current = string.sub(ev, 10)
                    if current == "CHANNEL" and arg8 then current = "CHANNEL" .. arg8 end
                end
                local r1, r2 = stock(ev)
                current = saved
                return r1, r2
            end
        end
        for i = 1, NUM_CHAT_WINDOWS or 7 do hook_frame(getglobal("ChatFrame" .. i)) end
    elseif event == "PLAYER_TARGET_CHANGED" then learn("target")
    elseif event == "UPDATE_MOUSEOVER_UNIT" then learn("mouseover")
    elseif event == "GUILD_ROSTER_UPDATE" then
        for i = 1, GetNumGuildMembers and GetNumGuildMembers(true) or 0 do
            local name, _, _, _, class = GetGuildRosterInfo(i)
            -- A row with no name is the guild's record not landed yet: each row read then signals
            -- GUILD_ROSTER_UPDATE once more when it lands, so stop at the first.
            if not name then break end
            -- the roster gives the localized class; map it back through the unit classes seen
            if name and class and fileOf[class] then classes[name] = fileOf[class] end
        end
    elseif event == "WHO_LIST_UPDATE" then
        for i = 1, GetNumWhoResults and GetNumWhoResults() or 0 do
            local name, _, _, _, class = GetWhoInfo(i)
            if name and class and fileOf[class] then classes[name] = fileOf[class] end
        end
    else
        learn("player")
        for i = 1, 4 do learn("party" .. i) end
        for i = 1, GetNumRaidMembers and GetNumRaidMembers() or 0 do learn("raid" .. i) end
    end
end)
