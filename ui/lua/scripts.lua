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
    if not slot then error("Usage: GetPlayerAuraDuration(auraSlot)", 2) end
    slot = math.floor(slot)
    if slot < 0 or slot > 47 then return nil end
    if not UnitExists("player") then return nil end
    local spell = player_aura_slots()[slot + 1] or 0
    local expiry = __nampower_aura_expiry(slot) or 0
    if expiry <= 0 then return spell, 0, 0 end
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
    local id = num(spellId)
    if not id then error("Usage: IsAuraHidden(spellId)", 2) end
    id = math.floor(id)
    if id == 0 then return 1 end
    local _, _, _, _, _, attr, attrEx, a1, a2, a3 = __nampower_spell(id)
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
    local id = num(spellId)
    if not id then error("Usage: GetSpellDuration(spellId [, ignoreModifiers])", 2) end
    id = math.floor(id)
    local d = __nampower_spell(id)
    if not d then return nil end
    if d < 0 then d = 0 end
    if num(ignoreModifiers) and num(ignoreModifiers) ~= 0 then return d end
    return __nampower_mod_apply(id, 1, d)
end

function GetSpellIconTexture(iconId)
    local id = num(iconId)
    if not id then error("Usage: GetSpellIconTexture(spellIconId)", 2) end
    id = math.floor(id)
    if id < 0 then return nil end
    local path = __nampower_icon_path(id)
    if not path or path == "" or string.find(path, "QuestionMark") then return nil end
    return path
end

-- ── Unit lookup ──────────────────────────────────────────────────────────────────────────
function GetRaidTargets()
    local t = {}
    for i = 1, 8 do t[i] = UnitGUID("mark" .. i) or "0x0000000000000000" end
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
            local ok, name, rank = pcall(GetSpellNameAndRankForId, tonumber(id))
            if not ok or not name then return end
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
-- The implicit targets IsSpellInRange measures (spell_scripts.cpp's validTargetTypes).
local RANGE_TARGETS = { [1] = true, [5] = true, [6] = true, [21] = true, [23] = true, [25] = true,
    [26] = true, [35] = true, [45] = true, [53] = true, [57] = true, [61] = true, [63] = true }

-- Script_IsSpellInRange/IsSpellUsable's argument: a number is a spell id (0 an error), a string a
-- spellbook name.
local function spell_arg(spell, fn)
    local n = tonumber(spell)
    if n then
        n = math.floor(n)
        if n == 0 then error("Unable to parse spell id", 3) end
        return n
    end
    if type(spell) ~= "string" then error("Usage: " .. fn .. "(spellName)", 3) end
    local id = GetSpellIdForName(spell)
    if not id or id == 0 then
        error("Unable to determine spell id from spell name, possibly because it isn't in your spell book.  Try " .. fn .. "(SPELL_ID) instead", 3)
    end
    return id
end

-- IsSpellInRange(spell[, target]) -> 1 in range, 0 out of range, -1 when the spell's first
-- implicit target is not one range applies to. The distance is UnitXP's (benilla's UnitXP mod).
function IsSpellInRange(spell, target)
    local id = spell_arg(spell, "IsSpellInRange")
    local _, _, _, minRange, maxRange, _, _, _, _, _, t1 = __nampower_spell(id)
    if not minRange then error("Spell not found", 2) end
    if not RANGE_TARGETS[t1 or 0] then return -1 end
    if not UnitExists("player") then error("IsSpellInRange: active player not available", 2) end
    target = type(target) == "string" and target or "target"
    if not UnitExists(target) then return 0 end
    if UnitIsUnit(target, "player") then return 1 end
    if not __unitxp_distance then return 0 end
    local d = __unitxp_distance("player", target, "")
    if not d then return 0 end
    if d > (maxRange or 0) then return 0 end
    if (minRange or 0) > 0 and d < minRange then return 0 end
    return 1
end

-- IsSpellUsable(spell) -> usable, outOfMana: the action-bar verdict of a bar slot holding the
-- spell (the reactive spells live there); off the bars, its mana cost against the player's mana.
function IsSpellUsable(spell)
    local id = spell_arg(spell, "IsSpellUsable")
    local d, icon = __nampower_spell(id)
    if not d then error("Spell not found", 2) end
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
-- ── Items (item_scripts.cpp) ─────────────────────────────────────────────────────────────
-- The client's absolute slots: equipment 0-18, backpack 23-38, bank 39-62, buyback 69-80,
-- keyring 81-96; bags 1-4 and bank bags 5-10 are their own containers.

-- GetUnitGuidFromLuaParam: a number is a guid; a string is a unit token, else a whole "0x" hex
-- guid. "0x%016X", or nil for none.
local function guid_param(v)
    local n = type(v) == "number" and v or (type(v) == "string" and tonumber(v))
    if n then return string.format("0x%016X", n) end
    if type(v) ~= "string" or v == "" then return nil end
    local g = GetUnitGUID(v)
    if g then return g end
    if string.find(v, "^0[xX]%x+$") and string.len(v) <= 18 then
        local hex = string.upper(string.sub(v, 3))
        return "0x" .. string.rep("0", 16 - string.len(hex)) .. hex
    end
    return nil
end

local function player_guid()
    local g = __nampower_inv_state()
    return g
end

local function bank_open()
    local _, open = __nampower_inv_state()
    return open
end

-- The item at a bag's Lua slot, or nil; ConvertLuaSlot's bags.
local function at(bag, luaSlot)
    if bag == 0 then return __nampower_slot(luaSlot - 1 + 23) end
    if bag == -1 then return __nampower_slot(luaSlot - 1 + 39) end
    if bag == -2 then return __nampower_slot(luaSlot - 1 + 81) end
    return __nampower_bag_slot(bag, luaSlot - 1)
end

local function display_name(id)
    local ok, name = pcall(GetItemStatsField, id, "displayName")
    return ok and name or nil
end

-- DoesItemMatch: by id, else by the cached record's name, case-insensitively.
local function item_matches(id, wantId, wantName)
    if wantId and wantId ~= 0 then return id == wantId end
    if wantName then
        local name = display_name(id)
        return name ~= nil and name ~= "" and lower(name) == lower(wantName)
    end
    return false
end

-- FindPlayerItem: equipment, backpack, bags 1-4, then the bank while it is open.
-- -> bag (-999 for equipment), slot0 / nil
local function find_item(wantId, wantName)
    if not player_guid() then return nil end
    for slot = 0, 18 do
        local it = __nampower_slot(slot)
        if it and item_matches(it.itemId, wantId, wantName) then return -999, slot, it end
    end
    for slot = 0, 15 do
        local it = __nampower_slot(23 + slot)
        if it and item_matches(it.itemId, wantId, wantName) then return 0, slot, it end
    end
    for bag = 1, 4 do
        for slot = 0, (__nampower_bag(bag) or 0) - 1 do
            local it = __nampower_bag_slot(bag, slot)
            if it and item_matches(it.itemId, wantId, wantName) then return bag, slot, it end
        end
    end
    if bank_open() then
        for slot = 0, 23 do
            local it = __nampower_slot(39 + slot)
            if it and item_matches(it.itemId, wantId, wantName) then return -1, slot, it end
        end
        for bag = 5, 10 do
            for slot = 0, (__nampower_bag(bag) or 0) - 1 do
                local it = __nampower_bag_slot(bag, slot)
                if it and item_matches(it.itemId, wantId, wantName) then return bag, slot, it end
            end
        end
    end
    return nil
end

-- FindPlayerItemSlot(itemIdOrName) -> bag, slot (1-based); equipment is (nil, slot 1-19).
function FindPlayerItemSlot(item)
    if not player_guid() then error("Unable to get player unit", 2) end
    local wantId, wantName
    if tonumber(item) then wantId = math.floor(tonumber(item))
    elseif type(item) == "string" then wantName = item
    else error("Usage: FindPlayerItemSlot(itemName) or FindPlayerItemSlot(itemId)", 2) end
    local bag, slot = find_item(wantId, wantName)
    if not bag then return nil, nil end
    if bag == -999 then return nil, slot + 1 end
    return bag, slot + 1
end

-- The bag and Lua slot of a found item, for the use helpers.
local function use_at(bag, slot, target)
    local onSelf = target == "player" and 1 or nil
    if target and target ~= "player" and UnitExists(target) then
        if bag == nil then UseInventoryItem(slot) else UseContainerItem(bag, slot, onSelf) end
        if SpellIsTargeting() then SpellTargetUnit(target) end
        return 1
    end
    if bag == nil then UseInventoryItem(slot, onSelf) else UseContainerItem(bag, slot, onSelf) end
    return 1
end

function UseItemIdOrName(item, target)
    local wantId, wantName
    if tonumber(item) then wantId = math.floor(tonumber(item))
    elseif type(item) == "string" then wantName = item
    else error("Usage: UseItemIdOrName(itemIdOrName, [target])", 2) end
    local bag, slot = find_item(wantId, wantName)
    if not bag then return 0 end
    if bag == -999 then return use_at(nil, slot + 1, target) end
    return use_at(bag, slot + 1, target)
end

local function trinket_slot(which)
    local n = num(which)
    if n == 1 or n == 13 then return 13 end
    if n == 2 or n == 14 then return 14 end
    for _, s in ipairs({ 13, 14 }) do
        local it = __nampower_slot(s - 1)
        if it and item_matches(it.itemId, n, not n and which) then return s end
    end
    return nil
end

function UseTrinket(which, target)
    local s = trinket_slot(which)
    if not s or not __nampower_slot(s - 1) then return -1 end
    return use_at(nil, s, target)
end

-- GetTrinkets([copy]): every trinket worn (slots 13, 14) and in the backpack and bags 1-4.
function GetTrinkets(copy)
    local out = {}
    if not player_guid() then return out end
    local function push(bag, luaSlot, it)
        if not it then return end
        local ok, inv = pcall(GetItemStatsField, it.itemId, "inventoryType")
        if not ok or inv ~= 12 then return end
        local display = GetItemStatsField(it.itemId, "displayInfoID") or 0
        local tex = display > 0 and GetItemIconTexture(display)
        table.insert(out, {
            itemId = it.itemId, bagIndex = bag, slotIndex = luaSlot,
            trinketName = display_name(it.itemId) or "Unknown",
            itemLevel = GetItemStatsField(it.itemId, "itemLevel") or 0,
            texture = tex or "Interface\\Icons\\INV_Misc_QuestionMark",
        })
    end
    for _, slot in ipairs({ 12, 13 }) do push(nil, slot + 1, __nampower_slot(slot)) end
    for slot = 0, 15 do push(0, slot + 1, __nampower_slot(23 + slot)) end
    for bag = 1, 4 do
        for slot = 0, (__nampower_bag(bag) or 0) - 1 do push(bag, slot + 1, __nampower_bag_slot(bag, slot)) end
    end
    return out
end

-- GetEquippedItems([unit|guid]): the player's item objects, or another player's visible items.
function GetEquippedItems(...)
    local guid
    if arg.n >= 1 then
        guid = guid_param(arg[1])
        if not guid then
            error("Usage: GetEquippedItems() or GetEquippedItems(unitStr) or GetEquippedItems(guid)", 2)
        end
    else
        guid = player_guid()
    end
    local out = {}
    if guid == player_guid() then
        for slot = 0, 18 do out[slot + 1] = __nampower_slot(slot) end
        return out
    end
    if __nampower_visible(guid, 0) == false then
        if not (UnitExists(guid)) then error("Unable to get unit", 2) end
        error("Cannot inspect unit", 2)
    end
    for slot = 0, 18 do out[slot + 1] = __nampower_visible(guid, slot) or nil end
    return out
end

function GetEquippedItem(...)
    if arg.n < 2 then error("Usage: GetEquippedItem(unitStr, slot) or GetEquippedItem(guid, slot)", 2) end
    local guid = guid_param(arg[1])
    if not guid then error("Usage: GetEquippedItem(unitStr, slot) or GetEquippedItem(guid, slot)", 2) end
    local slot = tonumber(arg[2])
    if not slot then error("Slot must be a number between 1 and 19", 2) end
    slot = math.floor(slot)
    if slot < 1 or slot > 19 then error("Slot must be between 1 and 19", 2) end
    if guid == player_guid() then return __nampower_slot(slot - 1) end
    local v = __nampower_visible(guid, slot - 1)
    if v == false then
        if not (UnitExists(guid)) then error("Unable to get unit", 2) end
        error("Cannot inspect unit", 2)
    end
    return v
end

function GetBagItem(...)
    if arg.n < 2 then error("Usage: GetBagItem(bagIndex, slot)", 2) end
    local bag = tonumber(arg[1])
    if not bag then error("Bag index must be a number", 2) end
    bag = math.floor(bag)
    local luaSlot = tonumber(arg[2])
    if not luaSlot then error("Slot must be a number", 2) end
    luaSlot = math.floor(luaSlot)
    local abs = luaSlot - 1
    if bag == 0 then
        if abs + 23 < 23 or abs + 23 > 38 then error("Slot must be between 1 and 16 for bag 1", 2) end
        return __nampower_slot(abs + 23)
    elseif bag >= 1 and bag <= 4 then
        local size = __nampower_bag(bag)
        if not size then return nil end
        if abs < 0 or abs >= size then error("Slot exceeds bag size", 2) end
        return __nampower_bag_slot(bag, abs)
    elseif bag == -1 then
        local s = abs + 39
        if not bank_open() and s >= 39 and s <= 62 then error("Bank is not open", 2) end
        if (s >= 39 and s <= 62) or (s >= 69 and s <= 80) then return __nampower_slot(s) end
        error("For bag -1, slot must be 1-24 (bank) or 31-42 (buyback) (Lua 1-indexed)", 2)
    elseif bag >= 5 and bag <= 10 then
        if not bank_open() then error("Bank is not open", 2) end
        local size = __nampower_bag(bag)
        if not size then return nil end
        if abs < 0 or abs >= size then error("Slot exceeds bag size", 2) end
        return __nampower_bag_slot(bag, abs)
    elseif bag == -2 then
        local s = abs + 81
        if s < 81 or s > 96 then error("For bag -2 (keyring), slot must be 1-16 (Lua 1-indexed)", 2) end
        return __nampower_slot(s)
    end
    error("Invalid bag index. Valid values: 0, 1-4, -1, 5-10 (bank), -2 (keyring)", 2)
end

-- GetSingleBagItems: a bag's table by Lua slot; nothing for a closed bank or a missing bag
-- object.
local function single_bag(bag)
    local t = {}
    if bag == 0 then
        for slot = 0, 15 do t[slot + 1] = __nampower_slot(23 + slot) end
        return t
    elseif bag == -1 then
        if not bank_open() then return end
        for slot = 0, 23 do t[slot + 1] = __nampower_slot(39 + slot) end
        return t
    elseif (bag >= 1 and bag <= 4) or (bag >= 5 and bag <= 10) then
        if bag >= 5 and not bank_open() then return end
        local size = __nampower_bag(bag)
        if not size then return t end
        for slot = 0, size - 1 do t[slot + 1] = __nampower_bag_slot(bag, slot) end
        return t
    end
    error("Invalid bag index. Valid values: 0 (backpack), 1-4, -1 (bank backpack), 5-10 (bank)", 3)
end

function GetBagItems(...)
    if arg.n == 1 then
        local bag = tonumber(arg[1])
        if not bag then error("Bag index must be a number", 2) end
        return single_bag(math.floor(bag))
    end
    local out = { [0] = single_bag(0) }
    for bag = 1, 4 do out[bag] = single_bag(bag) end
    if bank_open() then
        out[-1] = single_bag(-1)
        for bag = 5, 10 do out[bag] = single_bag(bag) end
    end
    return out
end

-- GetAmmo() -> ammo item id, its count in the backpack and bags 1-4; nil with none selected.
function GetAmmo()
    local guid, _, ammo = __nampower_inv_state()
    if not guid or not ammo or ammo == 0 then return nil end
    local total = 0
    for slot = 0, 15 do
        local it = __nampower_slot(23 + slot)
        if it and it.itemId == ammo then total = total + it.stackCount end
    end
    for bag = 1, 4 do
        for slot = 0, (__nampower_bag(bag) or 0) - 1 do
            local it = __nampower_bag_slot(bag, slot)
            if it and it.itemId == ammo then total = total + it.stackCount end
        end
    end
    return ammo, total
end

-- GetTrinketCooldown(slot|itemIdOrName): cooldown_scripts.cpp's. 1/13 and 2/14 are the trinket
-- slots; another number or a name is matched against the two trinkets, then found by name.
function GetTrinketCooldown(which)
    local n = tonumber(which)
    if not n and type(which) ~= "string" then
        error("Usage: GetTrinketCooldown(slot|itemIdOrName)", 2)
    end
    if not player_guid() then return -1 end
    local slot, searchId, searchName
    if n then
        n = math.floor(n)
        if n == 1 or n == 13 then slot = 12
        elseif n == 2 or n == 14 then slot = 13
        else searchId = n end
    else
        searchName = which
    end
    local it
    if slot then
        it = __nampower_slot(slot)
    else
        for _, s in ipairs({ 12, 13 }) do
            local c = __nampower_slot(s)
            if c and item_matches(c.itemId, searchId, searchName) then it = c break end
        end
    end
    if not it and searchName then
        local _, _, found = find_item(nil, searchName)
        if found then searchId = found.itemId end
    end
    return __nampower_item_cooldown(it and it.itemId or searchId or 0)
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
    local function matches(link, want)
        if type(want) == "number" then return item_id_of(link) == want end
        return lower(item_name_of(link)) == lower(want)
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
