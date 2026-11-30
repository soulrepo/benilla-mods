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
