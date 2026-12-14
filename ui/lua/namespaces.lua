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

-- C_Container.GetContainerItemID(bag, slot): the item id out of the slot's link; nothing for an
-- empty slot, and two numbers or it raises.
C_Container.GetContainerItemID = C_Container.GetContainerItemID or function(bag, slot)
    if not tonumber(bag) or not tonumber(slot) then
        error("Usage: C_Container.GetContainerItemID(bagIndex, slotIndex)", 2)
    end
    local link = GetContainerItemLink(bag, slot)
    if not link then return end
    local _, _, id = string.find(link, "item:(%d+)")
    id = tonumber(id)
    if not id or id == 0 then return end
    return id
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
        if kind == "Cooldown" then
            -- A later client's Cooldown: 1.12's cooldown Model, with the Cooldown methods.
            local name, parent, template = arg[1], arg[2], arg[3]
            local T = __classicapi_widget_types and __classicapi_widget_types.cooldown
            if T then
                -- grom's Cooldown (ref_widgets_cooldown.lua): a Frame with its countdown numbers.
                local f = stock("Frame", name, parent)
                T.setup(f)
                if type(template) == "string" then
                    for t in string.gfind(template, "[^,%s]+") do
                        local apply = T.templates[string.lower(t)]
                        if apply then apply(f) end
                    end
                end
                return f
            end
            local ok, f = pcall(stock, "Model", name, parent, "CooldownFrameTemplate")
            if not ok then f = stock("Model", name, parent) end
            -- 1.12's CooldownFrame_SetTimer body for the model, inline: the global may be
            -- ClassicAPI's, which hands a Cooldown back to SetCooldown.
            f.SetCooldown = f.SetCooldown or function(self, start, duration, modRate)
                start, duration = tonumber(start) or 0, tonumber(duration) or 0
                if start > 0 and duration > 0 then
                    self.start, self.duration, self.stopping = start, duration, 0
                    if self.SetSequence then self:SetSequence(0) end
                    self:Show()
                else
                    self:Hide()
                end
            end
            f.Clear = f.Clear or function(self)
                self.start, self.duration = 0, 0
                self:Hide()
            end
            f.GetCountdownFontString = f.GetCountdownFontString or function(self)
                if not self.__countdown then
                    self.__countdown = self:CreateFontString(nil, "OVERLAY", "GameFontHighlight")
                    self.__countdown:SetPoint("CENTER", self, "CENTER", 0, 0)
                end
                return self.__countdown
            end
            local isType = f.IsObjectType
            f.IsObjectType = function(self, t)
                if t == "Cooldown" then return 1 end
                return isType(self, t)
            end
            f.GetCooldownTimes = f.GetCooldownTimes or function(self)
                return (self.start or 0) * 1000, (self.duration or 0) * 1000
            end
            for _, m in ipairs({ "SetDrawEdge", "SetDrawSwipe", "SetDrawBling", "SetReverse",
                "SetHideCountdownNumbers", "SetSwipeColor", "SetSwipeTexture", "SetEdgeTexture",
                "SetCountdownFont", "SetUseCircularEdge", "SetDrawFlash", "SetMinimumCountdownDuration",
                "SetCountdownFormatter", "SetCountdownAbbrevThreshold", "Pause", "Resume" }) do
                f[m] = f[m] or function() end
            end
            return f
        end
        return stock(kind, unpack(arg))
    end
end

-- CLASSIC_API_VERSION: the DLL's version, packed X*10000 + Y*100 + Z; addons gate on it (pfUI
-- shows "ClassicAPI isn't loaded" without it, and warns below its minimum, 1.24.1). The latest
-- release, v1.24.5; mod.toml's ported_version is the source this port follows.
CLASSIC_API_VERSION = CLASSIC_API_VERSION or 12405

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
C_AddOns.GetAddOnDependencies = C_AddOns.GetAddOnDependencies or GetAddOnDependencies
-- GetAddOnOptionalDependencies(index | name): the .toc's OptionalDeps, one return each.
C_AddOns.GetAddOnOptionalDependencies = C_AddOns.GetAddOnOptionalDependencies or function(a)
    local name = a
    if type(a) == "number" then name = GetAddOnInfo(a) end
    if not name then return end
    local ok, raw = pcall(GetAddOnMetadata, name, "OptionalDeps")
    if not (ok and raw) then ok, raw = pcall(GetAddOnMetadata, name, "OptionalDependencies") end
    if not (ok and raw) then return end
    local out = {}
    for dep in string.gfind(raw, "[^,%s]+") do table.insert(out, dep) end
    return unpack(out)
end
GetAddOnOptionalDependencies = GetAddOnOptionalDependencies or C_AddOns.GetAddOnOptionalDependencies

-- C_ColorUtil: color codes and the HSV helpers ColorMixin uses.
C_ColorUtil = C_ColorUtil or {}
local function byte(v) v = math.floor((tonumber(v) or 0) * 255 + 0.5); if v < 0 then return 0 elseif v > 255 then return 255 end return v end
C_ColorUtil.GenerateTextColorCode = C_ColorUtil.GenerateTextColorCode or function(c)
    return string.format("%02x%02x%02x%02x", byte(c.a or 1), byte(c.r), byte(c.g), byte(c.b))
end
C_ColorUtil.WrapTextInColor = C_ColorUtil.WrapTextInColor or function(text, c)
    return "|c" .. C_ColorUtil.GenerateTextColorCode(c) .. tostring(text) .. "|r"
end
C_ColorUtil.ConvertRGBToHSV = C_ColorUtil.ConvertRGBToHSV or function(r, g, b)
    local max, min = math.max(r, g, b), math.min(r, g, b)
    local d, h = max - min, 0
    if d > 0 then
        if max == r then h = math.mod((g - b) / d, 6)
        elseif max == g then h = (b - r) / d + 2
        else h = (r - g) / d + 4 end
        h = h * 60
        if h < 0 then h = h + 360 end
    end
    return h, (max > 0) and d / max or 0, max
end
C_ColorUtil.ConvertHSVToHSL = C_ColorUtil.ConvertHSVToHSL or function(h, s, v)
    local l = v * (1 - s / 2)
    local sl = (l == 0 or l == 1) and 0 or (v - l) / math.min(l, 1 - l)
    return h, sl, l
end

-- Totem slots: 1.12 reports none to the UI, so no slot holds a totem.
GetTotemTimeLeft = GetTotemTimeLeft or function() return 0 end
-- GetTotemInfo is totems.lua.

-- C_QuestLog.IsQuestDataCachedByID: quest text is asked for on demand here; report it cached.
C_QuestLog.IsQuestDataCachedByID = C_QuestLog.IsQuestDataCachedByID or function() return true end

-- C_QuestLog.GetQuestIDForLogIndex (SuperWoW's global when present) and
-- C_Item.IsItemDataCachedByID (whether GetItemInfo answers yet).
C_QuestLog.GetQuestIDForLogIndex = C_QuestLog.GetQuestIDForLogIndex
    or function(i) return GetQuestIDForLogIndex and GetQuestIDForLogIndex(i) end
C_Item.IsItemDataCachedByID = C_Item.IsItemDataCachedByID
    or function(item) return GetItemInfo(tonumber(item) or item) ~= nil end

-- GetActionInfo(slot) -> "spell", spellID | "macro", macroIndex | "item", itemID; nil for an
-- empty slot. 1.12 cannot say what a slot holds, so the slot's tooltip names it, and the name is
-- looked up: a macro by its text, an item through GetItemInfo, else the spell of that name.
do
    local scan
    function GetActionInfo(slot)
        if not HasAction(slot) then return nil end
        local macro = GetActionText(slot)
        if macro then
            return "macro", GetMacroIndexByName and GetMacroIndexByName(macro) or nil
        end
        if not scan then
            scan = CreateFrame("GameTooltip", "ClassicAPIActionScan", nil, "GameTooltipTemplate")
            scan:SetOwner(WorldFrame, "ANCHOR_NONE")
        end
        scan:ClearLines()
        scan:SetOwner(WorldFrame, "ANCHOR_NONE")
        scan:SetAction(slot)
        local line = getglobal("ClassicAPIActionScanTextLeft1")
        local name = line and line:GetText()
        if not name then return nil end
        local _, link = GetItemInfo(name)
        if link then
            local _, _, id = string.find(link, "item:(%d+)")
            return "item", tonumber(id)
        end
        local _, _, _, _, _, _, _, _, _, id = GetSpellInfo(name)
        return "spell", id
    end
end

-- ── The rest of what the Aegis addons call, over 1.12's API ──
C_GossipInfo = C_GossipInfo or {}
C_EventUtils = C_EventUtils or {}
C_Macro = C_Macro or {}

C_QuestLog.IsOnQuest = C_QuestLog.IsOnQuest or function(id)
    for i = 1, GetNumQuestLogEntries() do
        if C_QuestLog.GetQuestIDForLogIndex(i) == id then return true end
    end
    return false
end
C_QuestLog.GetTitleForQuestID = C_QuestLog.GetTitleForQuestID or function(id)
    for i = 1, GetNumQuestLogEntries() do
        if C_QuestLog.GetQuestIDForLogIndex(i) == id then return (GetQuestLogTitle(i)) end
    end
end
-- Quest details are not cached here: nil, which callers read as "not loaded yet".
C_QuestLog.GetQuestDetails = C_QuestLog.GetQuestDetails or function() return nil end

-- C_Item.GetItemCount(item[, includeBank]): the bags' count of an item id, name or link.
C_Item.GetItemCount = C_Item.GetItemCount or function(item)
    local want = item_id(item)
    local wantName = type(item) == "string" and not want and item or nil
    local n = 0
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) do
            local link = GetContainerItemLink(bag, slot)
            if link then
                local _, _, id = string.find(link, "item:(%d+)")
                local _, _, name = string.find(link, "%[(.-)%]")
                if (want and tonumber(id) == want) or (wantName and name == wantName) then
                    local _, count = GetContainerItemInfo(bag, slot)
                    n = n + (count or 1)
                end
            end
        end
    end
    return n
end
GetItemCount = GetItemCount or C_Item.GetItemCount
-- C_Item.GetItemInfo(item): the later clients' order (name, link, quality, itemLevel, minLevel,
-- itemType, itemSubType, stackCount, equipLoc, texture, sellPrice, classID, subclassID), with a
-- full hyperlink; nothing for no item. The global GetItemInfo keeps 1.12's order.
C_Item.GetItemInfo = C_Item.GetItemInfo or function(item)
    local id = item_id(item)
    if not id then return end
    local name, _, quality, minLevel, itemType, subType, stack, equipLoc, texture = GetItemInfo(id)
    if not name then return end
    local class, subclass, _, itemLevel = __classicapi_item_class(id)
    local _, _, _, hex = GetItemQualityColor(quality or 1)
    local link = (hex or "|cffffffff") .. "|Hitem:" .. id .. ":0:0:0|h[" .. name .. "]|h|r"
    if type(item) == "string" and string.find(item, "|Hitem:", 1, true) then link = item end
    return name, link, quality, itemLevel or 0, minLevel, itemType, subType, stack, equipLoc,
        texture, 0, class, subclass
end
C_Item.RequestLoadItemDataByID = C_Item.RequestLoadItemDataByID or function(item)
    local id = item_id(item)
    if id then GetItemInfo(id) end
end
C_Item.GetItemSellPriceByID = C_Item.GetItemSellPriceByID or function() return nil end

C_Spell.IsSpellInRange = C_Spell.IsSpellInRange or function() return nil end
C_Spell.GetSpellCooldown = C_Spell.GetSpellCooldown or function() return nil end

C_UnitAuras.GetUnitAuras = C_UnitAuras.GetUnitAuras or function(unit, filter)
    local out, i = {}, 1
    while true do
        local a = C_UnitAuras.GetAuraDataByIndex(unit, i, filter)
        if not a then break end
        out[i] = a
        i = i + 1
    end
    return out
end

local function gossip_list(f)
    local out, r, i = {}, { f() }, 1
    while r[i] do
        table.insert(out, { title = r[i], questLevel = r[i + 1] })
        i = i + 2
    end
    return out
end
C_GossipInfo.GetAvailableQuests = C_GossipInfo.GetAvailableQuests
    or function() return gossip_list(GetGossipAvailableQuests) end
C_GossipInfo.GetActiveQuests = C_GossipInfo.GetActiveQuests
    or function() return gossip_list(GetGossipActiveQuests) end
C_GossipInfo.SelectAvailableQuest = C_GossipInfo.SelectAvailableQuest or SelectGossipAvailableQuest
C_GossipInfo.SelectActiveQuest = C_GossipInfo.SelectActiveQuest or SelectGossipActiveQuest

C_LossOfControl.GetActiveLossOfControlDataCount = C_LossOfControl.GetActiveLossOfControlDataCount
    or function() return 0 end
C_LossOfControl.GetActiveLossOfControlData = C_LossOfControl.GetActiveLossOfControlData
    or function() return nil end

C_EventUtils.IsEventValid = C_EventUtils.IsEventValid or function(event)
    local f = CreateFrame("Frame")
    local ok = pcall(f.RegisterEvent, f, event)
    if ok then f:UnregisterEvent(event) end
    return ok
end

C_Macro.CreateMacro = C_Macro.CreateMacro or CreateMacro
C_Macro.EditMacro = C_Macro.EditMacro or EditMacro

-- C_ActionBar.EnableActionRangeCheck(slot, on): ACTION_RANGE_CHECK_UPDATE(slot, inRange,
-- checksRange) whenever an enabled slot's range changes, polled five times a second.
do
    local enabled, last, poll = {}, {}, nil
    local acc = 0
    local hadTarget = true
    C_ActionBar.EnableActionRangeCheck = C_ActionBar.EnableActionRangeCheck or function(slot, on)
        enabled[slot] = on and true or nil
        last[slot] = nil
        hadTarget = true
        if next(enabled) == nil then
            if poll then poll:Hide() end
            return
        end
        if not poll then
            poll = CreateFrame("Frame")
            poll:SetScript("OnUpdate", function()
                acc = acc + (arg1 or 0)
                if acc < 0.2 then return end
                acc = 0
                if not UnitExists("target") then
                    if not hadTarget then return end
                    hadTarget = false
                    for s in pairs(enabled) do
                        if last[s] ~= 0 then
                            last[s] = 0
                            __classicapi_fire("ACTION_RANGE_CHECK_UPDATE", s, false, false)
                        end
                    end
                    return
                end
                hadTarget = true
                for s in pairs(enabled) do
                    local r = IsActionInRange(s)
                    local inRange, checks = r == 1, r ~= nil
                    local key = (inRange and 1 or 0) + (checks and 2 or 0)
                    if last[s] ~= key then
                        last[s] = key
                        __classicapi_fire("ACTION_RANGE_CHECK_UPDATE", s, inRange, checks)
                    end
                end
            end)
        end
        poll:Show()
    end
end


-- C_Item.GetItemInfoInstant(item) -> itemID, itemType, itemSubType, itemEquipLoc, icon, classID,
-- subClassID. The strings and icon come from GetItemInfo, so an uncached item answers its id and
-- what the template cache has.
local function item_id(item)
    if type(item) == "number" then return item end
    if type(item) == "string" then
        local _, _, id = string.find(item, "item:(%d+)")
        return tonumber(id) or tonumber(item)
    end
end
C_Item.GetItemInfoInstant = C_Item.GetItemInfoInstant or function(item)
    local id = item_id(item)
    if not id then return end
    local _, _, _, _, itemType, subType, _, equipLoc, icon = GetItemInfo(id)
    local class, sub = __classicapi_item_class(id)
    return id, itemType, subType, equipLoc, icon, class, sub
end
GetItemInfoInstant = GetItemInfoInstant or C_Item.GetItemInfoInstant

-- IsDressableItem(item) -> 1 | nil (item/Dressable.cpp, 4.3.4's Script_IsDressableItem): the item,
-- or the item a recipe makes, can be equipped. `item` is an ID, a link or a carried item's name.
-- Item::Location::IDForArg: an ID, a link, or the name of a carried, or equipped item.
local function carried_item_id(item)
    local id = item_id(item)
    if id or type(item) ~= "string" then return id end
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) do
            local link = GetContainerItemLink(bag, slot)
            local _, _, lid, name = link and string.find(link, "item:(%d+).-%[(.-)%]")
            if name == item then return tonumber(lid) end
        end
    end
    for slot = 0, 19 do
        local link = GetInventoryItemLink("player", slot)
        local _, _, lid, name = link and string.find(link, "item:(%d+).-%[(.-)%]")
        if name == item then return tonumber(lid) end
    end
end
if not IsDressableItem then
    function IsDressableItem(item)
        local id = carried_item_id(item)
        if id and id > 0 and __classicapi_is_dressable(id) then return 1 end
        return nil
    end
end

-- IsHelpfulItem(item) / IsHarmfulItem(item) -> 1 | nil (item/Spell.cpp): the item's "Use:" spell
-- aims at a friend / an enemy, by the classifier behind IsHelpfulSpell. Uncached: nil.
local function use_spell_test(item, test)
    local id = carried_item_id(item)
    local spell = id and id > 0 and __classicapi_item_use_spell(id)
    if spell and test(spell) then return 1 end
    return nil
end
if not IsHelpfulItem then
    function IsHelpfulItem(item) return use_spell_test(item, __classicapi_is_helpful) end
end
if not IsHarmfulItem then
    function IsHarmfulItem(item) return use_spell_test(item, __classicapi_is_harmful) end
end
-- IsCurrentItem(item) -> 1 | nil (item/Current.cpp): the in-flight cast came from this item.
if not IsCurrentItem then
    function IsCurrentItem(item)
        local id = carried_item_id(item)
        if id and id > 0 and __classicapi_cast_item() == id then return 1 end
        return nil
    end
end
