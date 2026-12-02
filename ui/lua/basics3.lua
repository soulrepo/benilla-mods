-- ClassicAPI globals the addons in use call, third batch: crit chances, the tracking list,
-- trade skill and mail item ids.

local function item_id_of(link)
    if type(link) ~= "string" then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id)
end

function GetCritChance() return (__classicapi_crit()) end
function GetRangedCritChance() local _, r = __classicapi_crit() return r end

-- Tracking: the spells in the book that apply a tracking aura (44, 45, 151), in book order.
local TRACK = { [44] = true, [45] = true, [151] = true }
local function trackers()
    local out, i = {}, 1
    while true do
        local name, rank = GetSpellName(i, "spell")
        if not name then break end
        local full = (rank and rank ~= "") and (name .. "(" .. rank .. ")") or name
        local id = select(7, GetSpellInfo(full)) or select(7, GetSpellInfo(name))
        if id and __nampower_spell then
            local a = { select(8, __nampower_spell(id)) }
            if TRACK[a[1]] or TRACK[a[2]] or TRACK[a[3]] then
                table.insert(out, { slot = i, id = id, name = name })
            end
        end
        i = i + 1
    end
    return out
end
function GetNumTrackingTypes() return table.getn(trackers()) end
function GetTrackingInfo(index)
    local t = trackers()[tonumber(index) or 0]
    if not t then return nil end
    local tex = GetSpellTexture(t.slot, "spell")
    local active = GetTrackingTexture() and tex and string.lower(GetTrackingTexture()) == string.lower(tex)
    return t.name, tex, active and 1 or nil, "spell", t.id
end
function SetTracking(index, enabled)
    local t = trackers()[tonumber(index) or 0]
    if not t then return end
    local _, _, active = GetTrackingInfo(index)
    if enabled == false then
        if active then CancelTrackingBuff() end
    elseif not active then
        CastSpell(t.slot, "spell")
    end
end

function GetTradeSkillItemID(index) return item_id_of(GetTradeSkillItemLink(index)) end
function GetTradeSkillReagentItemID(index, reagent) return item_id_of(GetTradeSkillReagentItemLink(index, reagent)) end
function GetCraftReagentItemID(index, reagent) return item_id_of(GetCraftReagentItemLink(index, reagent)) end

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
