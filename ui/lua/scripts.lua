-- nampower's custom Lua functions (SCRIPTS.md, nampower v4.6.3), over 1.12's own calls and the
-- mod's Rust helpers (ui/scripts.rs). What benilla has no engine for is said at each function.

local B = bit.band

local function num(v) return tonumber(v) end
local function lower(s) return string.lower(s or "") end

local function item_id_of(link)
    if type(link) ~= "string" then return nil end
    local _, _, id = string.find(link, "item:(%d+)")
    return tonumber(id)
end

local function item_name_of(link)
    if type(link) ~= "string" then return nil end
    local _, _, name = string.find(link, "%[(.-)%]")
    return name
end

-- ── Player state ─────────────────────────────────────────────────────────────────────────
-- Moving: forward, backward, strafing, pitching, jumping or falling.
function PlayerIsMoving()
    return B(__nampower_move_flags(), 0x60CF) ~= 0 and 1 or nil
end
function PlayerIsRooted()
    return B(__nampower_move_flags(), 0x1000) ~= 0 and 1 or nil
end
function PlayerIsSwimming()
    return B(__nampower_move_flags(), 0x200000) ~= 0 and 1 or nil
end

-- ── Auras ────────────────────────────────────────────────────────────────────────────────
local function player_aura_slots()
    return GetUnitField("player", "aura") or {}
end

-- GetPlayerAuraDuration(slot) -> spellId, remainingMs, expirationMs (raw slots 0-47).
function GetPlayerAuraDuration(slot)
    slot = num(slot)
    if not slot or slot < 0 or slot > 47 then return nil end
    local spell = player_aura_slots()[slot + 1] or 0
    local expiry = __nampower_aura_expiry(slot) or 0
    if spell == 0 or expiry <= 0 then return spell, 0, 0 end
    local left = math.max(0, (expiry - GetTime()) * 1000)
    return spell, math.floor(left), math.floor(expiry * 1000)
end

function CancelPlayerAuraSpellId(spellId, ignoreMissing)
    spellId = num(spellId)
    if not spellId or spellId <= 0 then return 0 end
    if num(ignoreMissing) ~= 1 then
        local found = false
        for _, id in pairs(player_aura_slots()) do
            if id == spellId then found = true break end
        end
        if not found then return 0 end
    end
    __nampower_cancel_aura(spellId)
    return 1
end

function CancelPlayerAuraSlot(slot)
    slot = num(slot)
    if not slot or slot < 0 or slot > 47 then return 0 end
    local spell = player_aura_slots()[slot + 1] or 0
    if spell == 0 then return 0 end
    __nampower_cancel_aura(spell)
    return 1
end

-- Hidden: SPELL_ATTR_HIDDEN_CLIENTSIDE (0x80000000 of Attributes is not it in 1.12: 0x80 is
-- "do not display"), SPELL_ATTR_EX_NO_AURA_ICON (0x10000000), or a tracking aura (44, 45, 151).
function IsAuraHidden(spellId)
    local _, _, _, _, _, attr, attrEx, a1, a2, a3 = __nampower_spell(num(spellId) or 0)
    if not attr then return nil end
    if B(attr, 0x80) ~= 0 or B(attrEx, 0x10000000) ~= 0 then return 1 end
    for _, a in ipairs({ a1, a2, a3 }) do
        if a == 44 or a == 45 or a == 151 then return 1 end
    end
    return nil
end

-- ── Spell information ────────────────────────────────────────────────────────────────────
-- GetSpellDuration(spellId[, ignoreModifiers]) -> ms, with the player's duration modifiers
-- (op 1) unless asked not to.
function GetSpellDuration(spellId, ignoreModifiers)
    local id = num(spellId) or 0
    local d = __nampower_spell(id) or 0
    if ignoreModifiers and ignoreModifiers ~= 0 then return d end
    return __nampower_mod_apply(id, 1, d)
end

function GetSpellIconTexture(iconId)
    return __nampower_icon_path(num(iconId) or 0)
end

-- ── Unit lookup ──────────────────────────────────────────────────────────────────────────
function GetRaidTargets()
    local t = {}
    for i = 1, 8 do t[i] = UnitGUID("mark" .. i) end
    return t
end

function SetLocalRaidTargetIndex(unit, index)
    index = num(index)
    if type(unit) ~= "string" or not index or index < 0 or index > 8 then
        error("Usage: SetLocalRaidTargetIndex(unitToken, raidTargetIndex)", 2)
    end
    local guid = UnitGUID(unit)
    if not guid and index > 0 then return 0 end
    return __nampower_local_mark(index, guid) and 1 or 0
end

-- ── Spell casting and queuing ────────────────────────────────────────────────────────────
-- benilla has no network-timed spell queue: a queued spell or script runs as soon as nothing is
-- being cast or channeled and the global cooldown is over. One GCD spell and five others, as
-- nampower allows; scripts by priority (1 before everything, 2 before GCD spells, 3 last).

local casting, channeling = false, false
local queue = { first = {}, nongcd = {}, mid = {}, gcd = nil, last = {} }

local function on_gcd()
    -- The GCD shows on any spell in the book; the first one is enough.
    local start, duration = GetSpellCooldown(1, "spell")
    return start and start > 0 and duration and duration > 0 and duration <= 1.5
        and (start + duration - GetTime()) > 0
end

local function busy()
    return casting or channeling or on_gcd()
end

local function run(item)
    if item.script then
        local f = loadstring(item.script)
        if f then pcall(f) end
    else
        CastSpellByName(item.spell, item.unit)
    end
end

local function pump()
    if busy() then return end
    local item = table.remove(queue.first, 1) or table.remove(queue.nongcd, 1)
        or table.remove(queue.mid, 1)
    if not item and queue.gcd then item = queue.gcd; queue.gcd = nil end
    item = item or table.remove(queue.last, 1)
    if item then run(item) end
end

local driver = CreateFrame("Frame")
for _, ev in ipairs({ "SPELLCAST_START", "SPELLCAST_STOP", "SPELLCAST_FAILED", "SPELLCAST_INTERRUPTED",
        "SPELLCAST_CHANNEL_START", "SPELLCAST_CHANNEL_STOP" }) do
    driver:RegisterEvent(ev)
end
driver:SetScript("OnEvent", function()
    if event == "SPELLCAST_START" then casting = true
    elseif event == "SPELLCAST_CHANNEL_START" then channeling = true
    elseif event == "SPELLCAST_CHANNEL_STOP" then channeling = false
    else casting = false end
end)
driver:SetScript("OnUpdate", pump)

local function is_gcd_spell(name)
    -- A spell with no cooldown of its own triggers the GCD; nampower's split is by category.
    local id = GetSpellIdForName and GetSpellIdForName(name)
    if not id or id == 0 then return true end
    local rec = GetSpellRecField and GetSpellRecField(id, "categoryRecoveryTime")
    return rec == nil or rec == 0 or rec == 1500
end

function QueueSpellByName(name)
    if type(name) ~= "string" then error("Usage: QueueSpellByName(spellName)", 2) end
    if not busy() then CastSpellByName(name) return end
    local item = { spell = name }
    if is_gcd_spell(name) then
        queue.gcd = item
    elseif table.getn(queue.nongcd) < 5 then
        table.insert(queue.nongcd, item)
    end
end

function QueueScript(script, priority)
    if type(script) ~= "string" then error("Usage: QueueScript(script, [priority])", 2) end
    local item = { script = script }
    if not busy() then run(item) return end
    priority = num(priority) or 1
    if priority == 1 then table.insert(queue.first, item)
    elseif priority == 2 then table.insert(queue.mid, item)
    else table.insert(queue.last, item) end
end

-- Nothing here queues, so the no-queue casts are the plain casts.
function CastSpellByNameNoQueue(name, unit)
    return CastSpellByName(name, unit)
end

-- CastSpellNoQueue(spell, book[, unit]): a book slot, a spell name, or "spellId:N".
function CastSpellNoQueue(spell, book, unit)
    local pet = book == "pet" or book == 1 or book == BOOKTYPE_PET
    local bookType = pet and "pet" or "spell"
    if type(spell) == "string" then
        local _, _, id = string.find(spell, "^spellId:(%d+)$")
        if id then
            local name, rank = GetSpellNameAndRankForId and GetSpellNameAndRankForId(tonumber(id))
            if not name then return end
            spell = (rank and rank ~= "") and (name .. "(" .. rank .. ")") or name
        end
        return CastSpellByName(spell, unit)
    end
    local slot = num(spell)
    if not slot then return end
    if unit then
        local name, rank = GetSpellName(slot, bookType)
        if not name then return end
        return CastSpellByName((rank and rank ~= "") and (name .. "(" .. rank .. ")") or name, unit)
    end
    return CastSpell(slot, bookType)
end

-- Channels are never queued here, so there is no next tick to stop on.
function ChannelStopCastingNextTick() end

-- ── Range and usability ──────────────────────────────────────────────────────────────────
local SINGLE_TARGET = { [5] = true, [6] = true, [21] = true, [25] = true, [57] = true }

local function spell_id_of(spell)
    if type(spell) == "number" then return spell end
    if type(spell) == "string" then
        local id = GetSpellIdForName and GetSpellIdForName(spell)
        if id and id > 0 then return id end
    end
    return nil
end

-- IsSpellInRange(spell[, target]) -> 1 in range, 0 out of range, -1 not a single-target spell.
-- The distance is UnitXP's (benilla's UnitXP mod); without it, -1.
function IsSpellInRange(spell, target)
    local id = spell_id_of(spell)
    if not id then return -1 end
    local _, _, _, minRange, maxRange, _, _, _, _, _, t1 = __nampower_spell(id)
    if not t1 or not SINGLE_TARGET[t1] then return -1 end
    target = target or "target"
    if not UnitExists(target) then return 0 end
    if UnitIsUnit(target, "player") then return 1 end
    if not __unitxp_distance then return -1 end
    local d = __unitxp_distance("player", target, "")
    if not d then return 0 end
    if d > (maxRange or 0) then return 0 end
    if (minRange or 0) > 0 and d < minRange then return 0 end
    return 1
end

-- IsSpellUsable(spell) -> usable, outOfMana: the action-bar verdict of a bar slot holding the
-- spell (the reactive spells live there); off the bars, its mana cost against the player's mana.
function IsSpellUsable(spell)
    local id = spell_id_of(spell)
    if not id then return 0, 0 end
    local _, icon = __nampower_spell(id)
    if icon then
        local want = lower(icon)
        for slot = 1, 120 do
            if HasAction(slot) and GetActionText(slot) == nil and lower(GetActionTexture(slot)) == want then
                local usable, oom = IsUsableAction(slot)
                return usable and 1 or 0, oom and 1 or 0
            end
        end
    end
    local cost = GetSpellRecField and GetSpellRecField(id, "manaCost") or 0
    local power = GetSpellRecField and GetSpellRecField(id, "powerType") or 0
    if power == UnitPowerType("player") and cost > UnitMana("player") then return 0, 1 end
    return 1, 0
end

-- ── Cast information ─────────────────────────────────────────────────────────────────────
local function cast_now()
    local name, _, _, startMs, endMs, _, _, _, spellId = (CastingInfo or function() end)()
    if name then return spellId or 0, startMs, endMs, 0 end
    local cname, _, _, cstart, cend, _, _, cspell = (ChannelInfo or function() end)()
    if cname then return cspell or 0, cstart, cend, 3 end
    return nil
end

function GetCurrentCastingInfo()
    local id, _, _, kind = cast_now()
    id = id or 0
    -- benilla does not expose the auto-repeat spell, a pending on-swing spell or the swing state.
    return kind == 0 and id or 0, id, 0, (kind == 0 and id > 0) and 1 or 0,
        kind == 3 and 1 or 0, 0, 0
end

local castInfo, castSerial, lastCast = {}, 0, nil
function GetCastInfo()
    local id, startMs, endMs, kind = cast_now()
    if not id then return nil end
    if lastCast ~= startMs then castSerial = castSerial + 1; lastCast = startMs end
    local now = GetTime() * 1000
    local gs, gd = GetSpellCooldown(1, "spell")
    local gcdEnd = (gs and gs > 0 and gd <= 1.5) and (gs + gd) or 0
    castInfo.castId = castSerial
    castInfo.spellId = id
    castInfo.guid = UnitGUID("target") or "0x0000000000000000"
    castInfo.castType = kind
    castInfo.castStartS = startMs / 1000
    castInfo.castEndS = endMs / 1000
    castInfo.castRemainingMs = math.max(0, math.floor(endMs - now))
    castInfo.castDurationMs = math.floor(endMs - startMs)
    castInfo.gcdEndS = gcdEnd
    castInfo.gcdRemainingMs = math.max(0, math.floor((gcdEnd - GetTime()) * 1000))
    return castInfo
end

-- ── Cooldowns ────────────────────────────────────────────────────────────────────────────
local function cooldown_table(start, duration, enable, itemId, spellId)
    local now = GetTime()
    local remaining = (start and start > 0 and duration > 0) and math.max(0, start + duration - now) or 0
    local gcd = duration and duration > 0 and duration <= 1.5
    local t = {
        isOnCooldown = remaining > 0 and 1 or 0,
        cooldownRemainingMs = math.floor(remaining * 1000),
        itemId = itemId or 0,
        itemHasActiveSpell = (itemId and spellId) and 1 or 0,
        itemActiveSpellId = spellId or 0,
        individualStartS = (not gcd and start) or 0,
        individualDurationMs = (not gcd and duration) and math.floor(duration * 1000) or 0,
        individualRemainingMs = (not gcd) and math.floor(remaining * 1000) or 0,
        isOnIndividualCooldown = (not gcd and remaining > 0) and 1 or 0,
        categoryId = 0, categoryStartS = 0, categoryDurationMs = 0, categoryRemainingMs = 0,
        isOnCategoryCooldown = 0,
        gcdCategoryId = 133,
        gcdCategoryStartS = gcd and start or 0,
        gcdCategoryDurationMs = gcd and math.floor(duration * 1000) or 0,
        gcdCategoryRemainingMs = gcd and math.floor(remaining * 1000) or 0,
        isOnGcdCategoryCooldown = (gcd and remaining > 0) and 1 or 0,
    }
    return t
end

local function book_slot_of(id)
    local name, rank = GetSpellNameAndRankForId and GetSpellNameAndRankForId(id)
    if not name then return nil end
    local i = 1
    while true do
        local n, r = GetSpellName(i, "spell")
        if not n then return nil end
        if n == name and (r or "") == (rank or "") then return i end
        i = i + 1
    end
end

function GetSpellIdCooldown(spellId)
    local slot = book_slot_of(num(spellId) or 0)
    if not slot then return cooldown_table(0, 0, 1) end
    local start, duration, enable = GetSpellCooldown(slot, "spell")
    return cooldown_table(start, duration, enable)
end

-- Every place an item can be: equipped (nil, 1-19) and bags 0-4.
local function each_item(f)
    for slot = 1, 19 do
        local link = GetInventoryItemLink("player", slot)
        if link and f(nil, slot, link) then return end
    end
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            local link = GetContainerItemLink(bag, slot)
            if link and f(bag, slot, link) then return end
        end
    end
end

local function matches(link, want)
    if type(want) == "number" then return item_id_of(link) == want end
    return lower(item_name_of(link)) == lower(want)
end

local function item_cooldown(bag, slot)
    if bag == nil then return GetInventoryItemCooldown("player", slot) end
    return GetContainerItemCooldown(bag, slot)
end

function GetItemIdCooldown(itemId)
    itemId = num(itemId)
    local found
    each_item(function(bag, slot, link)
        if item_id_of(link) == itemId then found = { bag, slot } return true end
    end)
    if not found then return cooldown_table(0, 0, 1, itemId) end
    local start, duration, enable = item_cooldown(found[1], found[2])
    return cooldown_table(start, duration, enable, itemId)
end

-- ── Items ────────────────────────────────────────────────────────────────────────────────
-- FindPlayerItemSlot(item) -> bag, slot; equipped items are (nil, 0-18).
function FindPlayerItemSlot(item)
    local want = num(item) or item
    local rb, rs
    each_item(function(bag, slot, link)
        if matches(link, want) then
            rb, rs = bag, bag == nil and slot - 1 or slot
            return true
        end
    end)
    return rb, rs
end

local function use_at(bag, slot, target)
    local onSelf = target == "player" and 1 or nil
    if target and target ~= "player" and UnitExists(target) then
        -- SuperWoW's guid tokens let the cursor-less item use name a unit through the target.
        if bag == nil then UseInventoryItem(slot) else UseContainerItem(bag, slot, onSelf) end
        if SpellIsTargeting() then SpellTargetUnit(target) end
        return 1
    end
    if bag == nil then UseInventoryItem(slot, onSelf) else UseContainerItem(bag, slot, onSelf) end
    return 1
end

function UseItemIdOrName(item, target)
    local want = num(item) or item
    local done = 0
    each_item(function(bag, slot, link)
        if matches(link, want) then done = use_at(bag, slot, target) return true end
    end)
    return done
end

local function trinket_slot(which)
    local n = num(which)
    if n == 1 or n == 13 then return 13 end
    if n == 2 or n == 14 then return 14 end
    for _, s in ipairs({ 13, 14 }) do
        local link = GetInventoryItemLink("player", s)
        if link and matches(link, n or which) then return s end
    end
    return nil
end

function UseTrinket(which, target)
    local s = trinket_slot(which)
    if not s or not GetInventoryItemLink("player", s) then return -1 end
    return use_at(nil, s, target)
end

function GetTrinketCooldown(which)
    local s = trinket_slot(which)
    if not s or not GetInventoryItemLink("player", s) then return -1 end
    local start, duration, enable = GetInventoryItemCooldown("player", s)
    return cooldown_table(start, duration, enable, item_id_of(GetInventoryItemLink("player", s)))
end

local function item_info(bag, slot, link)
    local id = item_id_of(link)
    local count = 1
    if bag ~= nil then
        local _, c = GetContainerItemInfo(bag, slot)
        count = c or 1
    else
        count = GetInventoryItemCount("player", slot) or 1
    end
    local _, _, enchant = string.find(link or "", "item:%d+:(%d+)")
    local _, _, suffix = string.find(link or "", "item:%d+:%d+:(%d+)")
    local dur, maxDur
    if bag == nil and GetInventoryItemDurability then dur, maxDur = GetInventoryItemDurability(slot) end
    return {
        itemId = id, stackCount = count, duration = 0, spellChargesRemaining = 0, flags = 0,
        randomPropertiesId = tonumber(suffix) or 0, permanentEnchantId = tonumber(enchant) or 0,
        tempEnchantId = 0, tempEnchantmentTimeLeftMs = 0, tempEnchantmentCharges = 0,
        durability = dur, maxDurability = maxDur,
    }
end

function GetTrinkets(copy)
    local out = {}
    for i, s in ipairs({ 13, 14 }) do
        local link = GetInventoryItemLink("player", s)
        if link then
            local name, _, _, ilvl, _, _, _, _, tex = GetItemInfo(item_id_of(link))
            table.insert(out, { itemId = item_id_of(link), trinketName = name or "Unknown",
                texture = tex or GetInventoryItemTexture("player", s), itemLevel = ilvl or 0,
                bagIndex = nil, slotIndex = i })
        end
    end
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            local link = GetContainerItemLink(bag, slot)
            local id = item_id_of(link)
            if id then
                local name, _, _, ilvl, _, _, _, _, equip, tex = GetItemInfo(id)
                local _, _, inv = __classicapi_item_class and __classicapi_item_class(id)
                if inv == 12 then
                    table.insert(out, { itemId = id, trinketName = name or "Unknown",
                        texture = tex or (GetContainerItemInfo(bag, slot)), itemLevel = ilvl or 0,
                        bagIndex = bag, slotIndex = slot })
                end
            end
        end
    end
    return out
end

function GetEquippedItems(unit)
    unit = unit or "player"
    if not UnitExists(unit) then return nil end
    local out = {}
    for slot = 1, 19 do
        local link = GetInventoryItemLink(unit, slot)
        if link then out[slot] = item_info(nil, slot, link) end
    end
    return out
end

function GetEquippedItem(unit, slot)
    unit = unit or "player"
    local link = UnitExists(unit) and GetInventoryItemLink(unit, num(slot) or 0)
    if not link then return nil end
    return item_info(nil, slot, link)
end

local function bag_items(bag)
    local out = {}
    for slot = 1, GetContainerNumSlots(bag) or 0 do
        local link = GetContainerItemLink(bag, slot)
        if link then out[slot] = item_info(bag, slot, link) end
    end
    return out
end

function GetBagItems(bag)
    if bag then return bag_items(num(bag)) end
    local out = {}
    for b = -2, 10 do
        if (GetContainerNumSlots(b) or 0) > 0 then out[b] = bag_items(b) end
    end
    return out
end

function GetBagItem(bag, slot)
    local link = GetContainerItemLink(num(bag), num(slot))
    if not link then return nil end
    return item_info(num(bag), num(slot), link)
end

-- GetAmmo() -> ammo item id, total count in bags 0-4; nil with none equipped.
function GetAmmo()
    local link = GetInventoryItemLink("player", 0)
    local id = item_id_of(link)
    if not id then return nil end
    local total = 0
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) or 0 do
            if item_id_of(GetContainerItemLink(bag, slot)) == id then
                local _, c = GetContainerItemInfo(bag, slot)
                total = total + (c or 1)
            end
        end
    end
    return id, total
end

-- ── Utility ──────────────────────────────────────────────────────────────────────────────
-- LearnTalentRank(page, index, rank): 1.12 learns a talent one rank at a time.
function LearnTalentRank(page, index, rank)
    page, index, rank = num(page), num(index), num(rank)
    if not page or page < 1 or page > 3 or not index or index < 1 or index > 32
        or not rank or rank < 1 or rank > 5 then
        error("Usage: LearnTalentRank(talentPage, talentIndex, rank)", 2)
    end
    local name, _, _, _, current = GetTalentInfo(page, index)
    if not name then error("LearnTalentRank: no such talent", 2) end
    for _ = (current or 0) + 1, rank do LearnTalent(page, index) end
    return 1
end

-- The combat log file is written each frame, so there is nothing buffered to flush.
function CombatLogFlush() end

-- DisenchantAll(itemIdOrName | "greens|blues|purples", [includeSoulbound]): every matching item
-- in bags 0-4, one every 5 seconds, quest items always kept and soulbound ones unless asked.
do
    local scan
    local function soulbound(bag, slot)
        if not scan then
            scan = CreateFrame("GameTooltip", "NampowerDisenchantScan", nil, "GameTooltipTemplate")
        end
        scan:SetOwner(WorldFrame, "ANCHOR_NONE")
        scan:ClearLines()
        scan:SetBagItem(bag, slot)
        for i = 1, scan:NumLines() do
            local line = getglobal("NampowerDisenchantScanTextLeft" .. i)
            if line and line:GetText() == ITEM_SOULBOUND then return true end
        end
        return false
    end
    local QUAL = { greens = 2, blues = 3, purples = 4 }
    local job
    local function next_match()
        for bag = 0, 4 do
            for slot = 1, GetContainerNumSlots(bag) or 0 do
                local link = GetContainerItemLink(bag, slot)
                local id = item_id_of(link)
                if id then
                    local class, _, _, _, _, quality = __classicapi_item_class and __classicapi_item_class(id)
                    local ok
                    if job.quals then
                        ok = (class == 2 or class == 4) and job.quals[quality or -1]
                    else
                        ok = matches(link, job.item)
                    end
                    if ok and class ~= 12 and (job.soulbound or not soulbound(bag, slot)) then
                        return bag, slot, link
                    end
                end
            end
        end
    end
    local timer = CreateFrame("Frame")
    timer:Hide()
    local wait = 0
    local function step()
        local bag, slot, link = next_match()
        if not bag then
            DEFAULT_CHAT_FRAME:AddMessage("DisenchantAll: done.")
            job = nil
            timer:Hide()
            return 0
        end
        DEFAULT_CHAT_FRAME:AddMessage("DisenchantAll: disenchanting " .. (link or "?"))
        CastSpellByName("Disenchant")
        if SpellIsTargeting() then PickupContainerItem(bag, slot) end
        return 1
    end
    timer:SetScript("OnUpdate", function()
        wait = wait - arg1
        if wait > 0 then return end
        wait = 5
        if job then step() end
    end)
    function DisenchantAll(what, includeSoulbound)
        local quals
        if type(what) == "string" then
            for q in string.gfind(lower(what), "[^|]+") do
                if QUAL[q] then quals = quals or {}; quals[QUAL[q]] = true end
            end
        end
        job = { item = num(what) or what, quals = quals,
            soulbound = num(includeSoulbound) and num(includeSoulbound) ~= 0 }
        wait = 5
        local r = step()
        if r == 1 then timer:Show() end
        return r
    end
end
