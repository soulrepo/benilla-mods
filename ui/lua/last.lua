-- ClassicAPI's plain functions that act on the world, over ui/last.rs.

local function ns(name)
    local t = getglobal(name)
    if type(t) ~= "table" then t = {}; setglobal(name, t) end
    return t
end
local function whole(v)
    v = tonumber(v)
    if not v then return nil end
    return v < 0 and math.ceil(v) or math.floor(v)
end
local function text(v) return type(v) == "string" or type(v) == "number" end

-- Targeting (target/Nearest.cpp) and the camera ---------------------------------------------

local function direction(name, friend)
    setglobal(name, function(facing, angle)
        facing = tonumber(facing)
        if not facing then error("Usage: " .. name .. "(facing)", 2) end
        __classicapi_direction(friend, facing, tonumber(angle) or 0)
    end)
end
direction("TargetDirectionEnemy", false)
direction("TargetDirectionFriend", true)

-- Swimming up and down (input/Swim.cpp) -----------------------------------------------------

function JumpOrAscendStart()
    __classicapi_vertical(1, true)
    if not IsSwimming() then Jump() end
end
function AscendStop() __classicapi_vertical(1, false) end
function SitStandOrDescendStart()
    __classicapi_vertical(2, true)
    SitOrStand()
end
function DescendStop() __classicapi_vertical(2, false) end

-- Loot (loot/Unit.cpp, loot/UnitItem.cpp) ---------------------------------------------------

local Loot = ns("C_Loot")
function Loot.LootUnit(guid)
    if not text(guid) then error("Usage: C_Loot.LootUnit(guid)", 2) end
    if __classicapi_loot(guid) == nil then
        error("Usage: C_Loot.LootUnit(guid) \226\128\148 unparseable GUID", 2)
    end
end
function Loot.LootUnitItem(guid, itemID)
    if not text(guid) or not tonumber(itemID) then
        error("Usage: C_Loot.LootUnitItem(guid, itemID)", 2)
    end
    local asked = __classicapi_loot(guid, whole(itemID))
    if asked == nil then
        error("Usage: C_Loot.LootUnitItem(guid, itemID) \226\128\148 invalid guid", 2)
    end
    return asked
end

-- Items used at a unit (item/UseAtUnit.cpp) -------------------------------------------------

local function carried(item)
    if type(item) == "table" then
        if item.equipmentSlotIndex then return nil, item.equipmentSlotIndex end
        if item.bagID and item.slotIndex then return item.bagID, item.slotIndex end
        return nil
    end
    local id = tonumber(item)
    if not id and type(item) == "string" then
        local _, _, n = string.find(item, "item:(%d+)")
        id = tonumber(n)
    end
    local function same(link)
        if not link then return false end
        if id then
            local _, _, n = string.find(link, "item:(%d+)")
            return tonumber(n) == id
        end
        local _, _, name = string.find(link, "%[(.-)%]")
        return type(item) == "string" and name and string.lower(name) == string.lower(item)
    end
    for slot = 0, 19 do
        if same(GetInventoryItemLink("player", slot)) then return nil, slot end
    end
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) do
            if same(GetContainerItemLink(bag, slot)) then return bag, slot end
        end
    end
end

ns("C_Item").UseAtUnit = function(item, unit, placeGround)
    if not text(unit) then return false end
    local ground = placeGround == nil or placeGround ~= false
    local exists, guid = UnitExists(unit)
    if not exists then return false end
    guid = guid or UnitGUID(unit)
    local bag, slot = carried(item)
    if not slot then return false end
    if bag then
        if not GetContainerItemLink(bag, slot) then return false end
    elseif not GetInventoryItemLink("player", slot) then
        return false
    end
    if ground and SpellIsTargeting() then SpellStopTargeting() end
    if bag then UseContainerItem(bag, slot) else UseInventoryItem(slot) end
    if SpellIsTargeting() and SpellCanTargetUnit(unit) then
        SpellTargetUnit(unit)
    elseif ground then
        __classicapi_reticle_at(guid)
        __classicapi_cast_at_cursor()
    end
    return true
end

-- Map exploration (map/MapExploration.cpp) --------------------------------------------------

ns("C_MapExplorationInfo").GetExploredAreaIDsAtPosition = function(uiMapID, position)
    local id, x, y = whole(uiMapID), nil, nil
    if type(position) == "table" then
        if type(position.GetXY) == "function" then x, y = position:GetXY() else x, y = position.x, position.y end
    end
    if not id or not tonumber(x) or not tonumber(y) then return nil end
    local areas = __classicapi_explored_at(id, x, y)
    if not areas[1] then return nil end
    return areas
end

-- Name plate clicks (nameplate/HitTest.cpp) -------------------------------------------------

local P = ns("C_NamePlateManager")
function P.GetNamePlateHitTestInsets(kind)
    if not tonumber(kind) then
        error("Usage: local left, right, top, bottom = C_NamePlateManager.GetNamePlateHitTestInsets(type)", 2)
    end
    return __classicapi_plate_insets(whole(kind))
end
function P.SetNamePlateHitTestInsets(kind, left, right, top, bottom)
    if not (tonumber(kind) and tonumber(left) and tonumber(right) and tonumber(top) and tonumber(bottom)) then
        error("Usage: C_NamePlateManager.SetNamePlateHitTestInsets(type, left, right, top, bottom)", 2)
    end
    __classicapi_plate_insets(whole(kind), tonumber(left), tonumber(right), tonumber(top), tonumber(bottom))
end

-- Auctions of one size (auctionhouse/PostItem.cpp) ------------------------------------------

local TIMEOUT = 10
local RUN_TIMES = { 120, 480, 1440 }
local job
local poster = CreateFrame("Frame")
poster:Hide()

local function read_slot(bag, slot)
    local link = GetContainerItemLink(bag, slot)
    if not link then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    local _, count = GetContainerItemInfo(bag, slot)
    return { id = tonumber(id), count = math.abs(count or 1), 
        guid = C_Item.GetItemGUID({ bagID = bag, slotIndex = slot }) }
end
local function general(bag)
    if bag == 0 then return true end
    local link = GetInventoryItemLink("player", ContainerIDToInventoryID(bag))
    if not link then return false end
    local _, _, id = string.find(link, "item:(%d+)")
    local family = C_Item and C_Item.GetItemFamily and C_Item.GetItemFamily(tonumber(id))
    return (family or 0) == 0
end
local function free_slot()
    for bag = 0, 4 do
        if general(bag) then
            for slot = 1, GetContainerNumSlots(bag) do
                if not GetContainerItemLink(bag, slot) then return bag, slot end
            end
        end
    end
end
local function finish(ok)
    job = nil
    poster:Hide()
    if not ok then __classicapi_fire("AUCTION_MULTISELL_FAILURE") end
end
local function post(bag, slot, guid)
    job.guid, job.bag, job.slot = guid, bag, slot
    __classicapi_sell_slot(bag, slot)
    StartAuction(job.bid, job.buyout, job.time)
    job.phase, job.till = "post", GetTime() + TIMEOUT
end
poster:SetScript("OnUpdate", function()
    if not job then poster:Hide() return end
    if not __classicapi_auction_open() then return finish(false) end
    if job.phase == "idle" then
        if job.posted >= job.stacks then return finish(true) end
        local s = read_slot(job.srcBag, job.srcSlot)
        if not s or s.id ~= job.id or s.count < job.quantity then return finish(false) end
        if s.count == job.quantity then return post(job.srcBag, job.srcSlot, s.guid) end
        local bag, slot = free_slot()
        if not bag then return finish(false) end
        __classicapi_split(job.srcBag, job.srcSlot, bag, slot, job.quantity)
        job.bag, job.slot, job.phase, job.till = bag, slot, "split", GetTime() + TIMEOUT
        return
    end
    local w = read_slot(job.bag, job.slot)
    if job.phase == "split" then
        if w and w.id == job.id and w.count == job.quantity then return post(job.bag, job.slot, w.guid) end
    elseif not w or w.guid ~= job.guid then
        job.posted, job.phase = job.posted + 1, "idle"
        __classicapi_fire("AUCTION_MULTISELL_UPDATE", job.posted, job.stacks)
        return
    end
    if GetTime() >= job.till then finish(false) end
end)

local USAGE = "Usage: C_AuctionHouse.PostItem(itemLocation, duration, quantity, numStacks, bid [, buyout])"
ns("C_AuctionHouse").PostItem = function(location, duration, quantity, numStacks, bid, buyout)
    if type(location) ~= "table" then error(USAGE, 2) end
    if not (tonumber(duration) and tonumber(quantity) and tonumber(numStacks) and tonumber(bid)) then
        error(USAGE, 2)
    end
    local bag, slot = whole(location.bagID), whole(location.slotIndex)
    if not bag or not slot then return false, "itemLocation must be a { bagID, slotIndex } table" end
    duration, quantity, numStacks, bid = whole(duration), whole(quantity), whole(numStacks), whole(bid)
    local time = RUN_TIMES[duration]
    for _, t in ipairs(RUN_TIMES) do if t == duration then time = t end end
    if not time then return false, "invalid duration (use 1/2/3 or 120/480/1440)" end
    if quantity < 1 or quantity > 255 then return false, "quantity must be 1..255" end
    if numStacks < 1 then return false, "numStacks must be >= 1" end
    if bid < 1 then return false, "bid must be >= 1" end
    if not __classicapi_auction_open() then return false, "auction house is not open" end
    if job then return false, "a multi-post is already in progress" end
    local s = read_slot(bag, slot)
    if not s then return false, "source slot is empty" end
    if s.count < quantity * numStacks then return false, "not enough items for numStacks x quantity" end
    if s.count > quantity and not free_slot() then
        return false, "need at least one free general bag slot to split"
    end
    job = { srcBag = bag, srcSlot = slot, id = s.id, quantity = quantity, stacks = numStacks, posted = 0,
        bid = bid, buyout = whole(buyout) or 0, time = time, phase = "idle" }
    __classicapi_fire("AUCTION_MULTISELL_START", numStacks)
    poster:Show()
    return true
end
