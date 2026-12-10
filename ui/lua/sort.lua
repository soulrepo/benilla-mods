-- C_Container.SortBags / SortBankBags, ClassicAPI's order (src/container/SortBags.cpp), driven
-- from Lua over 1.12's own moves: partial stacks are combined first, then each slot that holds
-- the wrong item swaps with one that holds the right one, a few disjoint swaps a frame, waiting
-- out the server's locks between rounds.
--
-- Order: Hearthstone, gear (by the slot it goes into, then subtype, best quality first), then
-- consumables, reagents, trade goods, quest items, the rest best quality first; junk fills from
-- the far end. Within a group: class, subclass, name, fuller stacks first, then more charges left
-- first (the tooltip's "N Charges" count).
-- Locked items, items still loading and specialty bags (quivers, ammo, soul, herb bags) stay put.

local C = C_Container or {}
C_Container = C

local HEARTHSTONE = 6948
local SWAPS_PER_TICK = 6
local GIVE_UP = 20 -- seconds

local SLOT_ORDER = { 17, 13, 21, 14, 23, 26, 22, 15, 25, 24, 27, 28,
    1, 3, 16, 5, 20, 9, 10, 6, 7, 8, 2, 11, 12, 4, 19, 18, 0 }
local SLOT_RANK = {}
for i, t in ipairs(SLOT_ORDER) do SLOT_RANK[t] = i end

local CAT_HEARTH, CAT_GEAR, CAT_CONSUMABLE, CAT_REAGENT, CAT_TRADE, CAT_QUEST = 0, 1, 2, 3, 4, 5
local CAT_EPIC, CAT_RARE, CAT_UNCOMMON, CAT_PLAIN, CAT_JUNK = 6, 7, 8, 9, 10

local function on(cvar) return GetCVar(cvar) == "1" end

local function category(id, class, quality)
    if id == HEARTHSTONE then return CAT_HEARTH end
    if quality == 0 then return CAT_JUNK end
    if class == 2 or class == 4 then return CAT_GEAR end
    if class == 0 then return CAT_CONSUMABLE end
    if class == 5 then return CAT_REAGENT end
    if class == 7 then return CAT_TRADE end
    if class == 12 then return CAT_QUEST end
    if quality >= 4 then return CAT_EPIC end
    if quality == 3 then return CAT_RARE end
    if quality == 2 then return CAT_UNCOMMON end
    return CAT_PLAIN
end

local function id_of(link)
    if not link then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id)
end

-- A specialty bag (a quiver, an ammo pouch, a soul, herb or enchanting bag) is left alone.
local function general_bag(bag)
    if bag == 0 or bag == -1 then return true end
    local inv = ContainerIDToInventoryID and ContainerIDToInventoryID(bag)
    local id = inv and id_of(GetInventoryItemLink("player", inv))
    if not id then return true end
    local class, sub = __classicapi_item_class(id)
    if class == 11 then return false end
    if class == 1 and sub and sub ~= 0 then return false end
    return true
end

-- Every slot of `bags` in fill order, and what each holds.
local function scan(bags)
    local slots, items = {}, {}
    for _, bag in ipairs(bags) do
        if general_bag(bag) then
            for slot = 1, GetContainerNumSlots(bag) or 0 do
                local cell = { bag = bag, slot = slot }
                table.insert(slots, cell)
                local link = GetContainerItemLink(bag, slot)
                if link then
                    local _, count, locked = GetContainerItemInfo(bag, slot)
                    local id = id_of(link)
                    local class, sub, invtype, _, max, quality = __classicapi_item_class(id)
                    local name = GetItemInfo(id)
                    local charges = __classicapi_bag_charges(bag, slot) or 0
                    local it = { link = link, id = id, count = count or 1, cell = cell,
                        charges = charges < 0 and -charges or charges }
                    if locked or not class or not name then
                        it.pinned = true
                    else
                        it.class, it.sub, it.max, it.quality = class, sub, max or 1, quality or 1
                        it.name = string.lower(name)
                        it.cat = category(id, class, it.quality)
                        it.rank = SLOT_RANK[invtype or 0] or 99
                    end
                    it.key = link .. "#" .. it.count .. "#" .. it.charges
                    cell.item = it
                    table.insert(items, it)
                end
            end
        end
    end
    -- Right to left: the fill starts at the last slot of the last bag.
    if on("sortBagsRightToLeft") then
        local r = {}
        for k = table.getn(slots), 1, -1 do table.insert(r, slots[k]) end
        slots = r
    end
    return slots, items
end

local function precedes(a, b)
    if a.cat ~= b.cat then return a.cat < b.cat end
    local gear = a.cat == CAT_GEAR
    if gear and a.rank ~= b.rank then return a.rank < b.rank end
    if a.class ~= b.class then return a.class < b.class end
    if a.sub ~= b.sub then return a.sub < b.sub end
    if gear and a.quality ~= b.quality then return a.quality > b.quality end
    if a.name ~= b.name then return a.name < b.name end
    if a.count ~= b.count then return a.count > b.count end
    if a.charges ~= b.charges then return a.charges > b.charges end
    if a.id ~= b.id then return a.id < b.id end
    return a.link < b.link
end

local function locked_any(bags)
    for _, bag in ipairs(bags) do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            local _, _, locked = GetContainerItemInfo(bag, slot)
            if locked then return true end
        end
    end
    return false
end

-- Combine partial stacks of the same item: the emptiest into the fullest. Whether it moved any.
local function consolidate(bags)
    local _, items = scan(bags)
    local by = {}
    for _, it in ipairs(items) do
        if not it.pinned and it.max > 1 and it.count < it.max then
            by[it.link] = by[it.link] or {}
            table.insert(by[it.link], it)
        end
    end
    local moved = false
    for _, stacks in pairs(by) do
        if table.getn(stacks) > 1 then
            table.sort(stacks, function(a, b) return a.count > b.count end)
            local lo, hi = stacks[1], stacks[table.getn(stacks)]
            local room = lo.max - lo.count
            local n = math.min(room, hi.count)
            if n > 0 and not CursorHasItem() then
                if n == hi.count then
                    PickupContainerItem(hi.cell.bag, hi.cell.slot)
                else
                    SplitContainerItem(hi.cell.bag, hi.cell.slot, n)
                end
                PickupContainerItem(lo.cell.bag, lo.cell.slot)
                moved = true
            end
        end
    end
    return moved
end

-- Where each sortable item belongs: the fill order front to back, junk back to front.
local function targets(slots, items)
    local free = {}
    for i, cell in ipairs(slots) do
        if not (cell.item and cell.item.pinned) then table.insert(free, i) end
    end
    local main, junk = {}, {}
    for _, it in ipairs(items) do
        if not it.pinned then table.insert(it.cat == CAT_JUNK and junk or main, it) end
    end
    table.sort(main, precedes)
    table.sort(junk, precedes)
    local want = {}
    for k, it in ipairs(main) do want[free[k]] = it.key end
    local n = table.getn(free)
    for k, it in ipairs(junk) do want[free[n - k + 1]] = it.key end
    return want
end

-- One round of swaps; whether the bags are in order.
local function place(bags)
    local slots, items = scan(bags)
    local want = targets(slots, items)
    local cur = {}
    for i, cell in ipairs(slots) do cur[i] = cell.item and not cell.item.pinned and cell.item.key end
    local touched, sent = {}, 0
    local done = true
    for i = 1, table.getn(slots) do
        local w = want[i]
        if w and cur[i] ~= w then
            done = false
            if not touched[i] and sent < SWAPS_PER_TICK then
                for j = 1, table.getn(slots) do
                    if j ~= i and not touched[j] and cur[j] == w and want[j] ~= w then
                        if CursorHasItem() then return false end
                        PickupContainerItem(slots[j].bag, slots[j].slot)
                        PickupContainerItem(slots[i].bag, slots[i].slot)
                        cur[i], cur[j] = cur[j], cur[i]
                        touched[i], touched[j] = true, true
                        sent = sent + 1
                        break
                    end
                end
            end
        end
    end
    return done
end

local running
local driver = CreateFrame("Frame")
driver:Hide()
driver:SetScript("OnUpdate", function()
    local r = running
    if not r then this:Hide() return end
    if GetTime() - r.started > GIVE_UP or CursorHasItem() then
        running = nil
        this:Hide()
        return
    end
    if locked_any(r.bags) then return end
    if r.phase == "merge" then
        if not consolidate(r.bags) then r.phase = "place" end
        return
    end
    if place(r.bags) then
        running = nil
        this:Hide()
    end
end)

local bank_open = false
driver:RegisterEvent("BANKFRAME_OPENED")
driver:RegisterEvent("BANKFRAME_CLOSED")
driver:SetScript("OnEvent", function()
    if event == "BANKFRAME_OPENED" then bank_open = true
    elseif event == "BANKFRAME_CLOSED" then
        bank_open = false
        if running and running.bank then running = nil end
    end
end)

local function start(bags, bank)
    if running or CursorHasItem() then return end
    running = { bags = bags, bank = bank, phase = "merge", started = GetTime() }
    driver:Show()
end

C.SortBags = function()
    local bags = {}
    if not on("backpackAutosortDisabled") then table.insert(bags, 0) end
    for b = 1, 4 do table.insert(bags, b) end
    start(bags, false)
end
C.SortBankBags = function()
    if not bank_open then return end
    local bags = {}
    if not on("bankAutosortDisabled") then table.insert(bags, -1) end
    for b = 5, 10 do table.insert(bags, b) end
    start(bags, true)
end
C.IsSortRunning = C.IsSortRunning or function() return running ~= nil end
C.GetSortBagsRightToLeft = function() return on("sortBagsRightToLeft") end
C.SetSortBagsRightToLeft = function(v) SetCVar("sortBagsRightToLeft", v and "1" or "0") end
C.GetBackpackAutosortDisabled = function() return on("backpackAutosortDisabled") end
C.SetBackpackAutosortDisabled = function(v) SetCVar("backpackAutosortDisabled", v and "1" or "0") end
C.GetBankAutosortDisabled = function() return on("bankAutosortDisabled") end
C.SetBankAutosortDisabled = function(v) SetCVar("bankAutosortDisabled", v and "1" or "0") end
SortBags = SortBags or C.SortBags
SortBankBags = SortBankBags or C.SortBankBags
