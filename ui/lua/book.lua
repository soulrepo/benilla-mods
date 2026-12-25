-- nampower's spellbook helpers, over 1.12's GetSpellName and the mod's (name, rank) -> id map.

local function book_rows()
    local rows, i = {}, 1
    while true do
        local name, rank = GetSpellName(i, "spell")
        if not name then break end
        rows[i] = { name = name, rank = rank or "" }
        i = i + 1
    end
    return rows
end

-- GetSpellIdForName(name) -> the highest rank's spell id in your book, 0 when absent.
function GetSpellIdForName(name)
    if type(name) ~= "string" then error("Usage: GetSpellIdForName(spellName)", 2) end
    local lname, best = string.lower(name), 0
    local rows = book_rows()
    for i = 1, table.getn(rows) do
        local r = rows[i]
        if string.lower(r.name) == lname then
            best = __nampower_id(r.name, r.rank) or best
        end
    end
    return best
end

-- GetSpellSlotTypeIdForName(name) -> slot, bookType, spellId for the highest rank, or 0s.
function GetSpellSlotTypeIdForName(name)
    if type(name) ~= "string" then error("Usage: GetSpellSlotTypeIdForName(spellName)", 2) end
    local lname, slot, id = string.lower(name), 0, 0
    local rows = book_rows()
    for i = 1, table.getn(rows) do
        local r = rows[i]
        if string.lower(r.name) == lname then
            slot = i
            id = __nampower_id(r.name, r.rank) or 0
        end
    end
    if slot == 0 then return 0, "unknown", 0 end
    return slot, "spell", id
end

-- GetUnitGUID(unit): nampower's spelling of the unit's guid, "0x" and 16 hex digits.
function GetUnitGUID(unit)
    if type(unit) ~= "string" and type(unit) ~= "number" then error("Usage: GetUnitGUID(unitToken)", 2) end
    unit = tostring(unit)
    if unit == "" then return nil end
    local ok, guid = pcall(UnitGUID, unit)
    if ok and guid and guid ~= "0x0000000000000000" then return guid end
    local ok2, exists, g2 = pcall(UnitExists, unit)
    if ok2 and exists and g2 then return g2 end
    return nil
end

-- GetNampowerVersion() -> 4, 6, 3: the version this mod ports (mod.toml). Addons gate features
-- on it; the spell queue and some events are not built yet, and the addons that use them check
-- each function's presence too (SuperCleveRoidMacros' HasFeature, pfUI's nampower module).
function GetNampowerVersion() return 4, 6, 3 end

-- nampower's settings as CVars (its README's list and defaults), so addons can read and set
-- them. Only some change behaviour here yet; the rest are stored.
do
    local CVARS = {
    { "NP_ChannelLatencyReductionPercentage", "75" },
    { "NP_ChannelQueueWindowMs", "1500" },
    { "NP_ChatBubbleDistance", "60" },
    { "NP_ChatBubblesBattleground", "0" },
    { "NP_ChatBubblesRaid", "0" },
    { "NP_ChatBubblesWhisper", "0" },
    { "NP_CooldownQueueWindowMs", "250" },
    { "NP_DoomguardAutocastData", "" },
    { "NP_DoubleCastToEndChannelEarly", "0" },
    { "NP_EnableAuraCastEvents", "0" },
    { "NP_EnableAutoAttackEvents", "0" },
    { "NP_EnableEnhancedTooltips", "1" },
    { "NP_EnableLocalSetRaidTarget", "1" },
    { "NP_EnableSpellEnergizeEvents", "0" },
    { "NP_EnableSpellGoEvents", "0" },
    { "NP_EnableSpellHealEvents", "0" },
    { "NP_EnableSpellStartEvents", "0" },
    { "NP_EnableUnitEventsGuid", "1" },
    { "NP_EnableUnitEventsGuidFiltering", "1" },
    { "NP_EnableUnitEventsMouseover", "1" },
    { "NP_EnableUnitEventsParty", "1" },
    { "NP_EnableUnitEventsPet", "1" },
    { "NP_EnableUnitEventsRaid", "1" },
    { "NP_FelguardAutocastData", "" },
    { "NP_InfernalAutocastData", "" },
    { "NP_InterruptChannelsOutsideQueueWindow", "0" },
    { "NP_MaxBufferIncreaseMs", "30" },
    { "NP_MinBufferTimeMs", "55" },
    { "NP_NameplateDistance", "0" },
    { "NP_NonGcdBufferTimeMs", "100" },
    { "NP_OnSwingBufferCooldownMs", "500" },
    { "NP_OptimizeBufferUsingPacketTimings", "0" },
    { "NP_PreserveGreaterDemonAutocast", "1" },
    { "NP_PreventMountingWhenBuffCapped", "1" },
    { "NP_PreventRightClickPvPAttack", "0" },
    { "NP_PreventRightClickTargetChange", "0" },
    { "NP_QueueCastTimeSpells", "1" },
    { "NP_QueueChannelingSpells", "1" },
    { "NP_QueueInstantSpells", "1" },
    { "NP_QueueOnSwingSpells", "0" },
    { "NP_QueueSpellsOnCooldown", "1" },
    { "NP_QueueTargetingSpells", "1" },
    { "NP_QuickcastOnDoubleCast", "0" },
    { "NP_QuickcastTargetingSpells", "0" },
    { "NP_ReplaceMatchingNonGcdCategory", "0" },
    { "NP_RetryServerRejectedSpells", "1" },
    { "NP_SpamProtectionEnabled", "1" },
    { "NP_SpellQueueWindowMs", "500" },
    { "NP_TargetingQueueWindowMs", "500" }
    }
    -- The DLL registers these natively; 1.12 lets Lua create only 30 CVars in all, which
    -- addons already use, so the Rust half lifts the count around each one.
    for _, row in ipairs(CVARS) do
        __nampower_register_cvar(row[1], row[2])
    end
end
