-- ClassicAPI globals the addons in use call, third batch: crit chances, the tracking list,
-- trade skill and mail item ids.

local function item_id_of(link)
    if type(link) ~= "string" then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id)
end

function GetCritChance() return (__classicapi_crit()) end
function GetRangedCritChance() local _, r = __classicapi_crit() return r end

-- (spell/Tracking.cpp) Casts the tracker at `index`, or with no number cancels the active one.
function SetTracking(index)
    index = tonumber(index)
    if not index then return CancelTrackingBuff() end
    local slot = __classicapi_tracking_slot(index)
    if slot then CastSpell(slot, "spell") end
end

function GetTradeSkillItemID(index) return item_id_of(GetTradeSkillItemLink(index)) end
function GetTradeSkillReagentItemID(index, reagent) return item_id_of(GetTradeSkillReagentItemLink(index, reagent)) end
function GetCraftReagentItemID(index, reagent) return item_id_of(GetCraftReagentItemLink(index, reagent)) end

-- item/scrape: the itemID companions of the link readers (nil when there is nothing there).
local function need_number(v, usage) if not tonumber(v) then error(usage, 3) end end
local function need_kind(kind, usage)
    if kind ~= "reward" and kind ~= "choice" then error(usage, 3) end
end
function GetMerchantItemID(index)
    need_number(index, "Usage: GetMerchantItemID(index)")
    return item_id_of(GetMerchantItemLink(index))
end
function GetLootSlotItemID(slot)
    need_number(slot, "Usage: GetLootSlotItemID(slot)")
    return item_id_of(GetLootSlotLink(slot))
end
function GetLootRollItemID(rollID)
    need_number(rollID, "Usage: GetLootRollItemID(rollID)")
    return item_id_of(GetLootRollItemLink(rollID))
end
function GetQuestLogItemID(kind, index)
    local usage = "Usage: GetQuestLogItemID(\"reward\"|\"choice\", index)"
    need_kind(kind, usage)
    need_number(index, usage)
    return item_id_of(GetQuestLogItemLink(kind, index))
end
function GetQuestItemID(kind, index)
    local usage = "Usage: GetQuestItemID(\"reward\"|\"choice\", index)"
    need_kind(kind, usage)
    need_number(index, usage)
    return item_id_of(GetQuestItemLink(kind, index))
end
-- Mail and the auction sell slot give a name; the id comes from the item cache, as the links do.
function GetInboxItemID(mailID)
    need_number(mailID, "Usage: GetInboxItemID(mailID)")
    return item_id_of(GetInboxItemLink(mailID))
end
function GetAuctionSellItemID()
    local name = GetAuctionSellItemInfo()
    if not name then return nil end
    return item_id_of((select(2, GetItemInfo(name))))
end

-- Mail attachments: 1.12 gives the item's name; the link comes from the item cache.
function GetInboxItemLink(index)
    local name = GetInboxItem(index)
    if not name then return nil end
    return (select(2, GetItemInfo(name)))
end
function GetSendMailItemLink()
    local name = GetSendMailItem()
    if not name then return nil end
    return (select(2, GetItemInfo(name)))
end

-- GetInventoryItemsForSlot(slot, t): every item equipped or in bags 0-4 that can go in the slot,
-- keyed by the packed item location, valued by its link.
local SLOT_TYPES = {
    [1] = { 1 }, [2] = { 2 }, [3] = { 3 }, [4] = { 4 }, [5] = { 5, 20 }, [6] = { 6 }, [7] = { 7 },
    [8] = { 8 }, [9] = { 9 }, [10] = { 10 }, [11] = { 11 }, [12] = { 11 }, [13] = { 12 }, [14] = { 12 },
    [15] = { 16 }, [16] = { 13, 17, 21 }, [17] = { 13, 14, 22, 23 }, [18] = { 15, 25, 26, 28 }, [19] = { 19 },
}
function GetInventoryItemsForSlot(slot, out)
    out = out or {}
    local want = {}
    for _, t in ipairs(SLOT_TYPES[tonumber(slot) or 0] or {}) do want[t] = true end
    local function inv_type(link)
        local id = item_id_of(link)
        if not id then return nil end
        local _, _, inv = __classicapi_item_class(id)
        return inv
    end
    for s = 1, 19 do
        local link = GetInventoryItemLink("player", s)
        if link and want[inv_type(link)] then out[0x00100000 + s] = link end
    end
    for bag = 0, 4 do
        for s = 1, GetContainerNumSlots(bag) or 0 do
            local link = GetContainerItemLink(bag, s)
            if link and want[inv_type(link)] then out[0x00300000 + bag * 256 + s] = link end
        end
    end
    return out
end

-- C_Spell.CastAtCursor(spellIDOrName): the cast, its ground reticle placed under the cursor by
-- the app half when one goes up (the cast runs after this call, so true means it was started).
C_Spell = C_Spell or {}
C_Spell.CastAtCursor = function(spell)
    local known = type(spell) == "number" and GetSpellInfo(spell) or GetSpellInfo(spell)
    if not known then return false end
    if type(spell) == "number" then CastSpellByID(spell) else CastSpellByName(spell) end
    __classicapi_cast_at_cursor()
    return true
end
