-- ClassicAPI functions no installed addon calls, second part. Each block names its upstream file.

local function ns(name)
    local t = getglobal(name)
    if type(t) ~= "table" then t = {} setglobal(name, t) end
    return t
end
local floor = math.floor
local function is_number(v) return type(v) == "number" or (type(v) == "string" and tonumber(v) ~= nil) end
local function is_string(v) return type(v) == "string" or type(v) == "number" end
local function int(v) v = tonumber(v) if v < 0 then return math.ceil(v) end return floor(v) end
local function band(a, bit) return math.mod(floor(a / bit), 2) == 1 end

-- ── talent/Info.cpp, talent/SpellSet.cpp ─────────────────────────────────────────────────────
do
    local function player_class()
        local _, file = UnitClass("player")
        for id = 1, 11 do
            local info = C_CreatureInfo.GetClassInfo(id)
            if info and info.classFile == file then return id end
        end
        return 0
    end
    local function row(tab, index, class)
        if tab < 1 or index < 1 or class < 1 or class > 31 then return {} end
        return { __classicapi_talent_row(class, tab, index) }
    end
    -- GetTalentSpellID(tab, talent [, rank [, classID]]): the rank's spell, by default the learned
    -- rank's, or the first's.
    function GetTalentSpellID(tab, talent, rank, class)
        if not is_number(tab) or not is_number(talent) then
            error("Usage: GetTalentSpellID(tabIndex, talentIndex [, rank [, classID]])", 2)
        end
        tab, talent = int(tab), int(talent)
        if is_number(rank) then
            rank = int(rank)
            if rank < 1 or rank > 9 then return end
        elseif is_number(class) then
            rank = 1
        else
            local _, _, _, learned = __classicapi_talent(math.max(tab, 0), math.max(talent, 0))
            rank = math.max(learned or 0, 1)
        end
        local r = row(tab, talent, is_number(class) and int(class) or player_class())
        local spell = r[rank + 1]
        if spell and spell ~= 0 then return spell end
    end
    function GetTalentIDByIndex(tab, talent, class)
        if not is_number(tab) or not is_number(talent) then
            error("Usage: GetTalentIDByIndex(tabIndex, talentIndex [, classID])", 2)
        end
        return row(int(tab), int(talent), is_number(class) and int(class) or player_class())[1]
    end
    ns("C_SpellBook").IsClassTalentSpellBookItem = function(slot, bank)
        if is_number(bank) and int(bank) == 1 then return false end
        return __classicapi_talent_line(__classicapi_book_spell(slot, false))
    end
end

-- ── spell/SkillLine.cpp ──────────────────────────────────────────────────────────────────────
do
    local B = ns("C_SpellBook")
    B.GetSpellSkillLine = function(spell)
        local line = is_number(spell) and int(spell) > 0 and __classicapi_spell_line(int(spell)) or 0
        local name = line ~= 0 and __classicapi_skill_line(line)
        if not name then return nil, nil end
        return name, line
    end
    B.GetSkillLineName = function(id)
        if not is_number(id) or int(id) <= 0 then return nil end
        return (__classicapi_skill_line(int(id)))
    end
    B.GetSkillLineRank = function(id)
        if not is_number(id) or int(id) <= 0 then return nil end
        local _, rank, max, bonus = __classicapi_skill_line(int(id))
        if not rank then return nil end
        return rank, max, bonus
    end
end

-- ── unit/Power.cpp, unit/Flags.cpp, unit/Interaction.cpp ─────────────────────────────────────
do
    local HAPPINESS, COMBO, COUNT = 27, 4, 30
    local function slot_of(kind)
        if kind >= 0 and kind <= 3 then return kind end
        return kind == HAPPINESS and 4 or nil
    end
    local function alternate(kind) return kind == 10 or (kind >= 23 and kind <= 25) end
    local function type_arg(kind, required)
        if kind == nil then return not required, nil end
        if not is_number(kind) then return false end
        kind = math.mod(math.mod(int(kind), 256) + 256, 256)
        return kind < COUNT, kind
    end
    function UnitPartialPower(unit, kind)
        if not is_string(unit) or not type_arg(kind) then
            error("Usage: local partialPower = UnitPartialPower(unitToken [, powerType, unmodified])", 2)
        end
        return 0
    end
    function UnitHasPowerType(unit, kind)
        local ok, want = type_arg(kind, true)
        if not is_string(unit) or not ok then
            error("Usage: local hasPower = UnitHasPowerType(unitToken, powerType)", 2)
        end
        local _, slot, _, p1, p2, p3, p4, p5 = __classicapi_unit(unit)
        if not slot then return UnitExists(unit) ~= nil and (UnitPowerType(unit)) == want end
        local shown = slot == 4 and HAPPINESS or slot
        local me = UnitIsUnit(unit, "player")
        if want == COMBO then
            local _, class = UnitClass("player")
            return me and (class == "ROGUE" or class == "DRUID") or false
        end
        local at = slot_of(want)
        if not at then return false end
        if me then return (({ p1, p2, p3, p4, p5 })[at + 1] or 0) ~= 0 end
        return want == shown or (want == HAPPINESS and UnitIsUnit(unit, "pet") ~= nil)
    end
    -- What the stored value is divided by to be shown: rage 10, happiness 1000.
    function UnitPowerDisplayMod(kind)
        local slot = is_number(kind) and slot_of(int(kind))
        return slot == 1 and 10 or slot == 4 and 1000 or 1
    end
    function UnitIsPossessed(unit)
        if not is_string(unit) then error('Usage: UnitIsPossessed("unit")', 2) end
        local flags = __classicapi_unit(unit)
        return flags ~= nil and band(flags, 16777216)
    end
    function UnitHasLootInteraction(unit)
        if not is_string(unit) then error("Usage: local result = UnitHasLootInteraction(unit)", 2) end
        local _, _, lootable = __classicapi_unit(unit)
        return lootable == true
    end
end

-- ── unit/RaidTarget.cpp ──────────────────────────────────────────────────────────────────────
do
    local USAGE = "Usage: local nextAvailableRaidTargetMarkerIndex = GetNextAvailableRaidTargetMarkerIndex(startIndex [, "
        .. "reverseSearch, wrapSearch, treatDeadNonFriendlyAsAvailable])"
    function GetNextAvailableRaidTargetMarkerIndex(start, reverse, wrap, dead)
        if not is_number(start) then error(USAGE, 2) end
        local marks, at = __classicapi_marks(), int(start) - 1
        for _ = 1, 8 do
            if wrap then
                at = math.mod(math.mod(at, 8) + 8, 8)
            elseif at < 0 or at > 7 then
                break
            end
            local guid = marks[at + 1]
            if guid == "" or (dead and UnitExists(guid) and (UnitHealth(guid) or 1) <= 0
                and (UnitReaction(guid, "player") or 5) <= 4) then
                return at + 1
            end
            at = at + (reverse and -1 or 1)
        end
        return 0
    end
    RaidMarkerConsts = RaidMarkerConsts or { MAX_RAID_TARGETS_USER = 8, MAX_RAID_TARGETS_RESTRICTED = 8,
        MAX_VALID_RAID_TARGETS = 0, MAX_RAID_MARKERS = 8 }
end

-- ── group/Membership.cpp ─────────────────────────────────────────────────────────────────────
function UnitInAnyGroup(unit, party)
    if (unit ~= nil and not is_string(unit)) or (party ~= nil and not is_number(party)) then
        error("Usage: local result = UnitInAnyGroup([unit, partyIndex])", 2)
    end
    if party ~= nil and int(party) ~= LE_PARTY_CATEGORY_HOME then return false end
    unit = unit or "player"
    if not UnitExists(unit) then return false end
    if UnitIsUnit(unit, "player") then return GetNumRaidMembers() > 0 or GetNumPartyMembers() > 0 end
    return (UnitInParty(unit) or UnitInRaid(unit)) and true or false
end

-- ── pvp/Flag.cpp ─────────────────────────────────────────────────────────────────────────────
do
    local running, deadline = false, 0
    local function set(on)
        local changed = on or running
        running = on
        if changed then __classicapi_fire("PVP_TIMER_UPDATE", "player") end
    end
    local f = CreateFrame("Frame")
    f:RegisterEvent("UI_ERROR_MESSAGE")
    f:RegisterEvent("UI_INFO_MESSAGE")
    f:RegisterEvent("UNIT_FACTION")
    f:SetScript("OnEvent", function()
        if event == "UNIT_FACTION" then
            if arg1 == "player" and running and not UnitIsPVP("player") then set(false) end
        elseif arg1 == ERR_PVP_TOGGLE_ON then
            set(false)
        elseif arg1 == ERR_PVP_TOGGLE_OFF then
            deadline = GetTime() + 300
            set(UnitIsPVP("player") ~= nil)
        end
    end)
    function GetPVPDesired()
        local _, flags = __classicapi_self()
        return band(flags, 512)
    end
    -- The DLL sends CMSG_TOGGLE_PVP with the state asked for; the port's sends the bare toggle,
    -- so it goes only when the state differs.
    function SetPVP(on)
        if is_number(on) then on = tonumber(on) ~= 0 end
        if (on and true or false) ~= GetPVPDesired() then TogglePVP() end
    end
    ns("C_PvP").SetPVP = SetPVP
    -- Milliseconds, a second over: 301000 while none runs, 999 once it has run out.
    function GetPVPTimer()
        if not running then return 301000 end
        local left = floor((deadline - GetTime()) * 1000)
        return (left > 0 and left or -1) + 1000
    end
    function IsPVPTimerRunning() return running end
end

-- ── death/SelfResurrect.cpp ──────────────────────────────────────────────────────────────────
do
    local D = ns("C_DeathInfo")
    local function option()
        local name = HasSoulstone()
        if not name then return end
        local spell = __classicapi_self()
        if spell ~= 0 then return name, 0, spell end
        for bag = 0, 4 do
            for slot = 1, GetContainerNumSlots(bag) or 0 do
                local link = GetContainerItemLink(bag, slot)
                if link and string.find(link, "[" .. name .. "]", 1, true) then
                    local _, _, id = string.find(link, "item:(%d+)")
                    return name, 1, tonumber(id)
                end
            end
        end
    end
    D.GetSelfResurrectOptions = function()
        local name, kind, id = option()
        if not name then return {} end
        return { { name = name, optionType = kind, id = id, canUse = true, isLimited = false, priority = 0 } }
    end
    D.UseSelfResurrectOption = function(kind, id)
        if not is_number(kind) or not is_number(id) then
            error("Usage: C_DeathInfo.UseSelfResurrectOption(optionType, id)", 2)
        end
        local name, k, i = option()
        if name and k == int(kind) and i == int(id) then UseSoulstone() end
    end
    Enum.SelfResurrectOptionType = Enum.SelfResurrectOptionType or { Spell = 0, Item = 1 }
    local last = 0
    local f = CreateFrame("Frame")
    f:SetScript("OnUpdate", function()
        local spell = __classicapi_self()
        if spell ~= last then
            last = spell
            __classicapi_fire("SELF_RES_SPELL_CHANGED")
        end
    end)
end

-- ── player/LoginStatus.cpp ───────────────────────────────────────────────────────────────────
function IsLoggingOut()
    local _, _, leaving = __classicapi_self()
    return leaving
end
do
    local inside = false
    local f = CreateFrame("Frame")
    f:RegisterEvent("PLAYER_ENTERING_WORLD")
    f:RegisterEvent("PLAYER_LEAVING_WORLD")
    f:SetScript("OnEvent", function() inside = event == "PLAYER_ENTERING_WORLD" end)
    function IsPlayerInWorld() return inside end
end

-- ── chat/Send.cpp ────────────────────────────────────────────────────────────────────────────
ns("C_ChatInfo").SendChatMessage = function(message, kind, language, target)
    if type(language) == "number" then
        language = language >= 0 and __classicapi_language(floor(language)) or nil
        if not language then return end
    end
    return SendChatMessage(message, kind, language, target)
end

-- ── friendlist/IsFriend.cpp, IsIgnored.cpp, Who.cpp ──────────────────────────────────────────
do
    local F = ns("C_FriendList")
    local function guid_of(v)
        if type(v) == "string" and string.find(v, "^0[xX]%x+$") then return string.upper(string.sub(v, 3)) end
    end
    local function name_of(guid) 
        local _, _, _, _, _, name = GetPlayerInfoByGUID("0x" .. guid)
        return name
    end
    F.IsFriend = function(who)
        if not is_string(who) or who == "" then return false end
        local guid, name = guid_of(who), string.lower(who)
        for i = 1, F.GetNumFriends() do
            local info = F.GetFriendInfoByIndex(i)
            if info and ((guid and string.upper(string.sub(info.guid or "", 3)) == guid)
                or (not guid and string.lower(info.name or "") == name)) then
                return true
            end
        end
        return false
    end
    local function ignored(name)
        if not name then return false end
        name = string.lower(name)
        for i = 1, GetNumIgnores() do
            if string.lower(GetIgnoreName(i) or "") == name then return true end
        end
        return false
    end
    F.IsIgnored = function(who)
        if not is_string(who) or who == "" then return false end
        local guid = guid_of(who)
        if guid then return ignored(name_of(guid)) end
        return ignored(who)
    end
    F.IsIgnoredByGuid = function(guid)
        guid = guid_of(guid)
        return guid ~= nil and ignored(name_of(guid))
    end
    -- One query per five seconds; its answer goes to the who list, not the chat.
    local sent, waiting, to_ui, held = nil, 0, 0, nil
    local stock = SetWhoToUI
    function SetWhoToUI(v)
        to_ui = v
        if not held then stock(v) end
    end
    local function restore()
        if held then held = nil stock(to_ui) end
    end
    local f = CreateFrame("Frame")
    f:RegisterEvent("WHO_LIST_UPDATE")
    f:SetScript("OnEvent", function()
        if waiting > 0 then
            waiting = waiting - 1
            if waiting == 0 then restore() end
        end
    end)
    F.SendWhoQueryByName = function(name)
        if not is_string(name) then
            error('Usage: C_FriendList.SendWhoQueryByName("name")', 2)
        end
        name = tostring(name)
        if name == "" or (sent and GetTime() - sent < 5) then return false end
        if waiting > 0 and GetTime() - sent >= 10 then waiting = 0 restore() end
        if not held then held = true stock(1) end
        SendWho("n-" .. string.sub(name, 1, 61))
        sent, waiting = GetTime(), waiting + 1
        return true
    end
    F.IsWhoQueryPending = function() return waiting > 0 end
end

-- ── merchant/Frame.cpp, auctionhouse/Cancel.cpp, trainer/Service.cpp, tradeskill/Recipe.cpp ──
do
    local M = ns("C_MerchantFrame")
    M.GetItemInfo = function(slot)
        if not is_number(slot) then error("Usage: C_MerchantFrame.GetItemInfo(slot)", 2) end
        slot = int(slot)
        if slot < 1 or slot > GetMerchantNumItems() then return end
        local id = __classicapi_merchant_id(slot)
        if not id then return end
        local _, _, price, stack, available = GetMerchantItemInfo(slot)
        return { itemID = id, price = price, stackCount = stack, numAvailable = available,
            isPurchasable = true, isThrottled = false, hasExtendedCost = false }
    end
    M.IsMerchantItemRefundable = function() return false end
    M.IsSellAllJunkEnabled = function() return true end
    function CanCancelAuction(index)
        if not is_number(index) then error("Usage: CanCancelAuction(index)", 2) end
        index = int(index)
        return index >= 1 and index <= GetNumAuctionItems("owner") and 1 or nil
    end
end

-- ── loot/Nearby.cpp ──────────────────────────────────────────────────────────────────────────
ns("C_Loot").GetNearbyLootableUnits = function()
    local out = __classicapi_nearby_loot()
    for i = 1, table.getn(out) do out[i] = { guid = out[i] } end
    return out
end

-- ── macro/Execute.cpp, macro/Item.cpp ────────────────────────────────────────────────────────
function RunMacro(macro, button)
    if not is_string(macro) then error('Usage: RunMacro("macro" or index [, "button"])', 2) end
    __classicapi_macros.saved(macro, button)
end
function GetMacroItem(slot)
    if not is_number(slot) then error("Usage: GetMacroItem(macroSlot)", 2) end
    slot = int(slot)
    local _, _, body = GetMacroInfo(math.max(slot, 0))
    if not body then return end
    local ok, kind, id = pcall(__classicapi_macros.shown, slot, body)
    if ok and kind == "item" and id then
        local name, link = GetItemInfo(id)
        if name then
            if string.find(link, "^item:") then
                local _, _, quality = GetItemInfo(id)
                local _, _, _, hex = GetItemQualityColor(quality)
                link = hex .. "|H" .. link .. "|h[" .. name .. "]|h|r"
            end
            return name, link
        end
    end
end

-- ── action/ExtendedApi.cpp ───────────────────────────────────────────────────────────────────
do
    local A = ns("C_ActionBar")
    local function slot_of(slot, usage)
        if not is_number(slot) then error(usage, 3) end
        slot = int(slot)
        if slot >= 1 and slot <= 360 then return slot end
    end
    A.HasAction = function(slot)
        slot = slot_of(slot, "Usage: C_ActionBar.HasAction(actionID)")
        if slot then return HasAction(slot) ~= nil end
    end
    A.GetActionTexture = function(slot)
        slot = slot_of(slot, "Usage: C_ActionBar.GetActionTexture(actionID)")
        if slot then return GetActionTexture(slot) end
    end
end

-- ── pet/Stable.cpp ───────────────────────────────────────────────────────────────────────────
ns("C_StableInfo").GetStablePetInfo = function(index)
    local icon, name, level, family, loyalty = GetStablePetInfo(index)
    if not icon then return end
    return { icon = icon, name = name, level = level, familyName = family, loyaltyName = loyalty,
        slotID = tonumber(index), specialization = "", type = "", petAbilities = {}, specAbilities = {},
        displayID = 0, isFavorite = false, isExotic = false, uiModelSceneID = 718, petNumber = 0,
        creatureID = 0, specID = 0, loyaltyLevel = 0, happinessLevel = 0, experience = 0,
        experienceNeeded = 0 }
end

-- ── gossip/Info.cpp ──────────────────────────────────────────────────────────────────────────
do
    local G = ns("C_GossipInfo")
    -- `VAR_QUEST_GRAY_GAPS`' rule is the client's own grey test.
    local function trivial(level)
        return UnitLevel("player") - level > GetQuestGreenRange()
    end
    local function quests(active)
        local out = {}
        local _, _, _, rows = __classicapi_talk()
        for _, q in ipairs(rows) do
            if q[4] == active then
                local row = { title = q[2], questLevel = q[3], isTrivial = trivial(q[3]), frequency = 0,
                    repeatable = false, isLegendary = false, isIgnored = false, questID = q[1],
                    isImportant = false, isMeta = false, questInfoID = q[6] }
                if active then row.isComplete = q[5] end
                table.insert(out, row)
            end
        end
        return out
    end
    G.GetText = function() local _, text = __classicapi_talk() return text end
    G.GetAvailableQuests = function() return quests(false) end
    G.GetActiveQuests = function() return quests(true) end
    G.GetNumAvailableQuests = function() return table.getn(quests(false)) end
    G.GetNumActiveQuests = function() return table.getn(quests(true)) end
    G.GetOptions = function()
        local _, _, options = __classicapi_talk()
        local out = {}
        for i, o in ipairs(options) do
            out[i] = { gossipOptionID = o[1], name = o[3], icon = o[2], status = 0, flags = 0,
                selectOptionWhenOnlyOption = false, orderIndex = i }
        end
        return out
    end
    G.GetNumOptions = function() return table.getn(G.GetOptions()) end
    GetNumGossipAvailableQuests = GetNumGossipAvailableQuests or G.GetNumAvailableQuests
    GetNumGossipActiveQuests = GetNumGossipActiveQuests or G.GetNumActiveQuests
    GetNumGossipOptions = GetNumGossipOptions or G.GetNumOptions
    local function pick(field, want, text)
        for i, o in ipairs(G.GetOptions()) do
            if o[field] == want then
                if is_string(text) then SelectGossipOption(i, text) else SelectGossipOption(i) end
                return
            end
        end
    end
    G.SelectOption = function(id, text)
        if not is_number(id) then
            error("Usage: C_GossipInfo.SelectOption(optionID [, text, confirmed])", 2)
        end
        pick("gossipOptionID", int(id), text)
    end
    G.SelectOptionByIndex = function(index, text)
        if not is_number(index) then
            error("Usage: C_GossipInfo.SelectOptionByIndex(orderIndex [, text, confirmed])", 2)
        end
        pick("orderIndex", int(index), text)
    end
    local function quest(active, name)
        return function(id)
            if not is_number(id) then error("Usage: C_GossipInfo." .. name .. "(questID)", 2) end
            local kind = __classicapi_talk()
            for i, q in ipairs(quests(active)) do
                if q.questID == int(id) then
                    if kind == 1 then
                        (active and SelectGossipActiveQuest or SelectGossipAvailableQuest)(i)
                    else
                        (active and SelectActiveQuest or SelectAvailableQuest)(i)
                    end
                    return
                end
            end
        end
    end
    G.SelectAvailableQuest = quest(false, "SelectAvailableQuest")
    G.SelectActiveQuest = quest(true, "SelectActiveQuest")
    G.CloseGossip = function() CloseGossip() end
    Enum.GossipOptionStatus = Enum.GossipOptionStatus
        or { Available = 0, Unavailable = 1, Locked = 2, AlreadyComplete = 3 }
end

-- ── item/Bound.cpp, Openable.cpp, Usable.cpp, WeaponEnchant.cpp, cursor/Info.cpp ─────────────
do
    local I = ns("C_Item")
    local function guid_at(loc, name)
        if type(loc) ~= "table" then error("Usage: C_Item." .. name .. "(itemLocation)", 3) end
        return I.GetItemGUID(loc)
    end
    I.IsBound = function(loc)
        local guid = guid_at(loc, "IsBound")
        return guid ~= nil and band(__classicapi_item_object(guid), 1)
    end
    -- Openable (0x4) unless locked and not yet unlocked (0x4 of the item's own flags); a wrapped
    -- gift (0x200 on the template, 0x8 on the item) always.
    I.IsItemOpenable = function(loc)
        local guid = guid_at(loc, "IsItemOpenable")
        local r = guid and __classicapi_item_record(I.GetItemID(loc), true)
        if not r then return end
        local flags = __classicapi_item_object(guid)
        local openable = band(r.flags, 4)
        local gift = band(r.flags, 512) and band(flags, 8)
        return openable or gift, gift or (openable and (r.lockID == 0 or band(flags, 4)))
    end
    local function enchant(guid)
        if not guid then return false, 0, 0, 0 end
        local _, id, left, charges = __classicapi_item_object(guid)
        if id == 0 then return false, 0, 0, 0 end
        return true, left or 0, charges, id, left ~= nil
    end
    I.GetItemTempEnchantInfo = function(loc)
        local has, left, charges, id = enchant(guid_at(loc, "GetItemTempEnchantInfo"))
        return has, left, charges, id
    end
    ns("C_PaperDollInfo").GetTemporaryEnchantmentInfo = function(slot)
        if not is_number(slot) then
            error("Usage: C_PaperDollInfo.GetTemporaryEnchantmentInfo(slot)", 2)
        end
        slot = int(slot)
        if slot < 1 or slot > 19 then return end
        local has, left, charges, id, timed = enchant(__classicapi_equip_guid(slot))
        if not has then return end
        return { enchantID = id, remainingTimeMs = left, chargesRemaining = charges, hasExpirationTime = timed }
    end
    -- Carried or worn, its data cached; an item with no "Use:" spell is usable, one with takes the
    -- spell's own answer.
    I.IsUsableItem = function(item)
        local id = item ~= nil and I.GetItemIDForItemInfo(item)
        local r = id and __classicapi_item_record(id)
        if not r or (I.GetItemCount(id) or 0) <= 0 then return false, false end
        return __classicapi_item_spell_usable(r.useSpell or 0)
    end
    ns("C_Cursor").GetCursorItem = function()
        local guid = __classicapi_cursor_place()
        return guid and I.GetItemLocation(guid) or nil
    end
    ns("C_ActionBar").GetItemActionOnEquipSpellID = function(slot)
        if not is_number(slot) then
            error("Usage: C_ActionBar.GetItemActionOnEquipSpellID(actionID)", 2)
        end
        slot = int(slot)
        if slot < 1 or slot > 360 then return end
        local kind, id = GetActionInfo(slot)
        local r = kind == "item" and id and __classicapi_item_record(id)
        return r and r.equipSpell or nil
    end
end

-- ── merchant/Frame.cpp, trainer/Service.cpp, tradeskill/Recipe.cpp, spell/scrape/CraftID.cpp ─
do
    local function link_of(id)
        local name, link, quality = GetItemInfo(id)
        if not name then return nil end
        if string.find(link, "^|c") then return link end
        local _, _, _, hex = GetItemQualityColor(quality)
        return hex .. "|Hitem:" .. id .. ":0:0:0|h[" .. name .. "]|h|r"
    end
    local function row(kind, index, name)
        if not is_number(index) then error("Usage: " .. name, 3) end
        index = int(index)
        return index >= 1 and __classicapi_row_spell(kind, index) or nil
    end
    function GetBuybackItemLink(slot)
        if not is_number(slot) then error("Usage: GetBuybackItemLink(slot)", 2) end
        slot = int(slot)
        local id = slot >= 1 and __classicapi_buyback(slot)
        return id and link_of(id) or nil
    end
    function GetTrainerServiceItemLink(index)
        local spell = row("s", index, "GetTrainerServiceItemLink(index)")
        local item = spell and __classicapi_made_item(spell)
        return item and link_of(item) or nil
    end
    function GetTradeSkillRecipeLink(index)
        local spell = row("t", index, "GetTradeSkillRecipeLink(index)")
        if not spell or not __classicapi_is_tradespell(spell) then return end
        local line, name = C_SpellBook.GetSpellSkillLine(spell), GetSpellInfo(spell)
        return "|cffffd000|Henchant:" .. spell .. "|h[" .. (line and line .. ": " or "") .. name .. "]|h|r"
    end
    function GetTradeSkillDescription(index)
        local spell = row("t", index, "GetTradeSkillDescription(index)")
        local text = spell and C_Spell.GetSpellDescription(spell)
        return text ~= "" and text or nil
    end
    function GetCraftSpellID(index) return row("c", index, "GetCraftSpellID(craftIndex)") end
end

-- ── pvp/Arena.cpp: the maps whose areas carry AreaTable flag 0x80, 26 and 28; no match is rated ──
function IsActiveBattlefieldArena()
    local map = __classicapi_map_id()
    return map == 26 or map == 28, false
end

-- ── spell/Learn.cpp: LEARNED_SPELL_IN_SKILL_LINE(spellID, tab, nil) for a spell new to the book ──
do
    -- The book now and before its last change: a learn sends SPELLS_CHANGED, then its tab's event.
    local book, before = nil, nil
    local f = CreateFrame("Frame")
    f:RegisterEvent("PLAYER_ENTERING_WORLD")
    f:RegisterEvent("SPELLS_CHANGED")
    f:RegisterEvent("LEARNED_SPELL_IN_TAB")
    f:SetScript("OnEvent", function()
        if event ~= "LEARNED_SPELL_IN_TAB" then
            before, book = book, {}
            for tab = 1, GetNumSpellTabs() do
                local _, _, offset, count = GetSpellTabInfo(tab)
                for slot = offset + 1, offset + count do
                    local id = __classicapi_book_spell(slot, false)
                    if id and id ~= 0 then book[id] = tab end
                end
            end
        elseif before then
            for id, tab in pairs(book) do
                if tab == arg1 and not before[id] then
                    before[id] = tab
                    __classicapi_fire("LEARNED_SPELL_IN_SKILL_LINE", id, tab)
                end
            end
        end
    end)
end
