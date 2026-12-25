-- Completed quests on Turtle-lineage servers (ClassicAPI's src/quest/Completed.cpp):
-- QueryQuestsCompleted, GetQuestsCompleted, QUEST_QUERY_COMPLETE, C_QuestLog.IsQuestFlaggedCompleted
-- and C_QuestLog.GetAllCompletedQuestIDs. The list is asked for once per login and again after
-- each turn-in; the server answers with TWQUEST addon messages from the player, split every
-- 2000 characters, the last one shorter.

local SPLIT = 2000
local completed, incoming = {}, {}
local asked = false

local f = CreateFrame("Frame")
f:RegisterEvent("PLAYER_ENTERING_WORLD")
f:RegisterEvent("CHAT_MSG_ADDON")
f:RegisterEvent("CHAT_MSG_SYSTEM")
f:SetScript("OnEvent", function()
    if event == "PLAYER_ENTERING_WORLD" then
        if not asked then
            asked = true
            completed, incoming = {}, {}
            __classicapi_quest_query()
        end
    elseif event == "CHAT_MSG_ADDON" then
        if arg1 ~= "TWQUEST" or arg4 ~= UnitName("player") then return end
        local ids = arg2 or ""
        for id in string.gfind(ids, "%d+") do incoming[tonumber(id)] = true end
        if string.len(ids) >= SPLIT then return end
        completed, incoming = incoming, {}
        __classicapi_fire("QUEST_QUERY_COMPLETE")
    elseif event == "CHAT_MSG_SYSTEM" then
        -- "<quest> completed." after a turn-in: ask again (the server leaves repeatables out).
        local pattern = ERR_QUEST_COMPLETE_S and string.gsub(ERR_QUEST_COMPLETE_S, "%%s", ".+")
        if pattern and arg1 and string.find(arg1, "^" .. pattern .. "$") then
            __classicapi_quest_query()
        end
    end
end)

function QueryQuestsCompleted() __classicapi_quest_query() end

function GetQuestsCompleted(t)
    t = t or {}
    for id in pairs(completed) do t[id] = true end
    return t
end

C_QuestLog = C_QuestLog or {}
C_QuestLog.IsQuestFlaggedCompleted = function(id) return completed[tonumber(id) or 0] == true end
C_QuestLog.GetAllCompletedQuestIDs = function()
    local out = {}
    for id in pairs(completed) do table.insert(out, id) end
    table.sort(out)
    return out
end

-- School lockouts (CLASSICAPI_SCHOOL_LOCK from app/lockout.rs): C_LossOfControl.GetSchoolLockout
-- ([filterMask]) -> lockedMask[, seconds until every locked school is clear].
do
    local ends, starts = {}, {}   -- school index -> GetTime() end and start
    local l = CreateFrame("Frame")
    l:RegisterEvent("CLASSICAPI_SCHOOL_LOCK")
    l:SetScript("OnEvent", function() starts[arg1] = GetTime(); ends[arg1] = GetTime() + (arg2 or 0) / 1000 end)
    C_LossOfControl = C_LossOfControl or {}
    C_LossOfControl.GetSchoolLockout = function(filter)
        filter = tonumber(filter) or 0
        if filter == 0 then filter = 127 end
        local now, locked, longest = GetTime(), 0, 0
        for s = 0, 6 do
            local bit = 2 ^ s
            local e = ends[s]
            if math.mod(math.floor(filter / bit), 2) == 1 and e and e > now then
                locked = locked + bit
                longest = math.max(longest, e - now)
            end
        end
        if locked == 0 then return 0 end
        return locked, longest
    end
    GetSchoolLockout = GetSchoolLockout or C_LossOfControl.GetSchoolLockout

    -- The loss-of-control list (lossofcontrol/Info.cpp): live school lockouts, then each
    -- control-loss effect of my debuffs in UnitDebuff's order, kept once a frame the way 3.80.2's
    -- insert keeps it. LOSS_OF_CONTROL_ADDED("player", index) at each insert (a refresh only
    -- when its end moved later), LOSS_OF_CONTROL_UPDATE("player") once in a frame that changed it.
    local TYPES = {
        [1] = { "POSSESS", 5, 2 }, [2] = { "CONFUSE", 5, 2 }, [3] = { "CHARM", 5, 2 },
        [4] = { "FEAR", 5, 2 }, [5] = { "STUN", 5, 2 }, [6] = { "PACIFY", 3, 1 },
        [7] = { "ROOT", 1, 0 }, [8] = { "SILENCE", 3, 1 }, [9] = { "PACIFYSILENCE", 4, 1 },
        [10] = { "DISARM", 3, 1 }, [11] = { "SCHOOL_INTERRUPT", 2, 1 },
    }
    local MECHANICS = { "Charm", "Disorient", "Disarm", "Distract", "Fear", "Death Grip/Knockback",
        "Root", "Pacify", "Silence", "Sleep", "Snare", "Stun", "Freeze", "Incapacitate", "Bleed",
        "Provoke", "Polymorph", "Banish", "HW: Shield", "Shackle Undead", "Mounted", "Encounter 0",
        "Turn Undead", "Horror", "Invulnerability", "Interrupt", "Daze", "Discovery (alchemy)",
        "Magical Immunity", "Sap", "Enrage", "Wound", "Encounter 1", "Encounter 2", "Encounter 3",
        "Taunt" }
    local function display_text(e)
        local name = MECHANICS[e.mechanic] or TYPES[e.type][1]
        local key = "LOSS_OF_CONTROL_DISPLAY_" .. string.gsub(string.upper(name), "[^A-Z]", "_")
        local v = getglobal(key)
        if type(v) ~= "string" or v == "" then return key end
        return v
    end
    local list = {}
    local function same(a, b) return a.slot == b.slot and a.effect == b.effect and a.spell == b.spell end
    local function reached(t, at) return at and t >= at end
    -- The ends are read across two clocks, so one end comes out a hair apart from frame to frame.
    local function same_end(a, b)
        if not a or not b then return a == b end
        return math.abs(a - b) < 0.01
    end
    -- Spell ID -> its control effects, { index, type, mechanic, ... }: Spell.dbc's, so asked once.
    local effects_of = {}
    local function control_effects(id)
        local fx = effects_of[id]
        if not fx then
            fx = { __classicapi_control_effects(id) }
            if __classicapi_spell_family(id) then effects_of[id] = fx end
        end
        return fx
    end
    local aura = {}   -- the control-loss debuff being read, refilled for each
    local function collect()
        local out, now = {}, GetTime()
        for s = 0, 6 do
            local e = ends[s]
            if e and e > now then
                table.insert(out, { type = 11, spell = 0, slot = -1, effect = s, mechanic = 0,
                    school = 2 ^ s, endT = e, dur = e - (starts[s] or now) })
            end
        end
        for n, spell in ipairs({ __classicapi_harmful_spells("player") }) do
            local fx = control_effects(spell)
            local a = fx[1] and C_UnitAuras.GetAuraDataByIndex("player", n, "HARMFUL", aura)
            if a then
                local endT = (a.expirationTime and a.expirationTime > 0) and a.expirationTime or nil
                local dur = (endT and a.duration) or nil
                for i = 1, table.getn(fx), 3 do
                    table.insert(out, { type = fx[i + 1], spell = a.spellId, slot = n, effect = fx[i],
                        mechanic = fx[i + 2], school = 0, endT = endT, dur = dur,
                        instance = a.auraInstanceID })
                end
            end
        end
        return out
    end
    local function insert(e)
        local t = TYPES[e.type]
        if t[3] == 2 then
            for i = 1, table.getn(list) do
                local o = list[i]
                local ot = TYPES[o.type]
                if ot[2] < t[2] or ot[3] ~= 2 or (ot[2] == t[2] and o.endT and not reached(o.endT, e.endT or 0)) then
                    table.insert(list, i, e)
                    return i
                end
            end
        end
        table.insert(list, e)
        return table.getn(list)
    end
    local function index_of(e)
        for i = 1, table.getn(list) do if same(list[i], e) then return i end end
    end
    local tick = CreateFrame("Frame")
    tick:SetScript("OnUpdate", function()
        if not UnitExists("player") then return end
        local now_list, t = collect(), GetTime()
        if not now_list[1] and not list[1] then return end
        local changed = false
        local i = 1
        while i <= table.getn(list) do
            local live = false
            for _, e in ipairs(now_list) do live = live or same(list[i], e) end
            if live then i = i + 1 else table.remove(list, i); changed = true end
        end
        for _, e in ipairs(now_list) do
            local at = index_of(e)
            if not at then
                if not (e.endT and reached(t, e.endT)) then
                    local idx = insert(e)
                    changed = true
                    __classicapi_fire("LOSS_OF_CONTROL_ADDED", "player", idx)
                end
            else
                local old = list[at]
                if not (e.endT == nil and old.endT and reached(t, old.endT))
                    and not (same_end(old.endT, e.endT) and old.dur == e.dur and old.instance == e.instance) then
                    table.remove(list, at)
                    local idx = insert(e)
                    changed = true
                    if not reached(old.endT or 0, e.endT or 0) then
                        __classicapi_fire("LOSS_OF_CONTROL_ADDED", "player", idx)
                    end
                end
            end
        end
        if changed then __classicapi_fire("LOSS_OF_CONTROL_UPDATE", "player") end
    end)
    local function data(e)
        if not e then return nil end
        local t = TYPES[e.type]
        local d = { locType = t[1], spellID = e.spell, displayText = display_text(e),
            iconTexture = (e.spell ~= 0 and C_Spell.GetSpellTexture(e.spell)) or "",
            lockoutSchool = e.school, priority = t[2], displayType = t[3],
            auraInstanceID = e.instance }
        if e.endT then
            d.startTime = e.endT - (e.dur or 0)
            d.timeRemaining = math.max(0, e.endT - GetTime())
            d.duration = e.dur
        end
        return d
    end
    local function is_player(unit) return unit and UnitIsUnit(unit, "player") end
    C_LossOfControl.GetActiveLossOfControlDataCount = function() return table.getn(list) end
    C_LossOfControl.GetActiveLossOfControlDataCountByUnit = function(unit)
        return is_player(unit) and table.getn(list) or 0
    end
    C_LossOfControl.GetActiveLossOfControlData = function(index)
        return data(list[tonumber(index) or 0])
    end
    C_LossOfControl.GetActiveLossOfControlDataByUnit = function(unit, index)
        if not is_player(unit) then return nil end
        return data(list[tonumber(index) or 0])
    end
    local DURATION_USAGE = "Usage: local duration = C_LossOfControl.GetActiveLossOfControlDuration(unitToken, index)"
    C_LossOfControl.GetActiveLossOfControlDuration = function(unit, index)
        if type(unit) ~= "string" or not tonumber(index) then error(DURATION_USAGE, 2) end
        local e = is_player(unit) and list[math.floor(tonumber(index))]
        if not e then return nil end
        local d = C_DurationUtil.CreateDuration()
        if e.endT then d:SetTimeFromStart(e.endT - (e.dur or 0), e.dur or 0) end
        return d
    end

    -- Which spells an effect blocks (Blocks), and the block on one spell as start and end
    -- (LockoutForSpell): an effect with no timer answers at once as now, else the one ending last.
    local EVERY_CAST = { [1] = { 6, 177, 2 }, [2] = { 5 }, [3] = { 6, 177, 2 }, [4] = { 7 }, [5] = { 12 } }
    local SILENCED, PACIFIED = { 27, 12, 60 }, { 25, 12, 60 }
    local function blocks(e, spell)
        if e.type == 11 then
            return math.mod(math.floor(e.school / (__classicapi_spell_school(spell) or 1)), 2) == 1
        end
        local arm, prevention = EVERY_CAST[e.type], __classicapi_prevention(spell)
        if not arm and prevention == 1 and (e.type == 8 or e.type == 9) then arm = SILENCED end
        if not arm and prevention == 2 and (e.type == 6 or e.type == 9) then arm = PACIFIED end
        return arm ~= nil and not __classicapi_exempt(spell, unpack(arm))
    end
    local function lockout(spell)
        if not spell or spell <= 0 or not __classicapi_spell_school(spell) then return end
        local now, from, to = GetTime()
        for _, e in ipairs(list) do
            if not (e.endT and reached(now, e.endT)) and blocks(e, spell) then
                if not e.endT then return now, now end
                if not to or e.endT > to then
                    from, to = (e.dur and e.dur > 0) and e.endT - e.dur or now, e.endT
                end
            end
        end
        return from, to
    end
    local function span(spell)
        local from, to = lockout(spell)
        if not from then return 0, 0 end
        return from, math.max(0, to - from)
    end
    local function info(spell, buf)
        local from, to = lockout(spell)
        local t = type(buf) == "table" and buf or {}
        t.startTime = from or 0
        t.duration = from and math.max(0, to - from) or 0
        t.modRate = 1
        t.isActive = t.startTime ~= 0 and t.duration ~= 0
        t.shouldReplaceNormalCooldown = false
        if from then
            local cd = C_Spell.GetSpellCooldown(spell)
            local ends = type(cd) == "table" and (cd.duration or 0) > 0 and cd.startTime + cd.duration
            t.shouldReplaceNormalCooldown = not ends or math.max(0, to - GetTime()) > math.max(0, ends - GetTime())
        end
        return t
    end
    local function object(spell)
        local d = C_DurationUtil.CreateDuration()
        local start, duration = span(spell)
        if start ~= 0 and duration ~= 0 then d:SetTimeFromStart(start, duration) end
        return d
    end
    local function known(spell) return (__classicapi_spell_text(spell)) end
    C_Spell.GetSpellLossOfControlCooldown = function(spell)
        local id = known(spell)
        if id then return span(id) end
    end
    C_Spell.GetSpellLossOfControlCooldownInfo = function(spell, buf)
        local id = known(spell)
        return id and info(id, buf) or nil
    end
    C_Spell.GetSpellLossOfControlCooldownDuration = function(spell)
        local id = known(spell)
        return id and object(id) or nil
    end
    -- An action slot's spell; 0 for one with none, nil outside the slots.
    local function action_spell(slot, usage)
        slot = tonumber(slot)
        if not slot then error(usage, 3) end
        slot = math.floor(slot)
        if slot < 1 or slot > 360 then return nil end
        local kind, id, sub = GetActionInfo(slot)
        if kind == "spell" then return tonumber(id) or 0 end
        if kind == "macro" and sub == "spell" then return tonumber(id) or 0 end
        if kind == "macro" and GetMacroSpell and id then
            local _, _, spell = GetMacroSpell(id)
            return tonumber(spell) or 0
        end
        if kind == "item" and id then
            local _, spell = C_Item.GetItemSpell(id)
            return tonumber(spell) or 0
        end
        return 0
    end
    C_ActionBar = C_ActionBar or {}
    C_ActionBar.GetActionLossOfControlCooldownInfo = function(slot, buf)
        local id = action_spell(slot,
            "Usage: local lossOfControlInfo = C_ActionBar.GetActionLossOfControlCooldownInfo(actionID)")
        if id then return info(id, buf) end
    end
    C_ActionBar.GetActionLossOfControlCooldownDuration = function(slot)
        local id = action_spell(slot,
            "Usage: local duration = C_ActionBar.GetActionLossOfControlCooldownDuration(actionID)")
        if id then return object(id) end
    end
    function GetSpellLossOfControlCooldown(spell, second)
        local id
        if tonumber(spell) then
            id = math.floor(tonumber(spell))
            if second ~= nil then
                local pet = second == "pet" or second == 1
                id = not pet and __classicapi_book_spell(id) or 0
            end
        elseif type(spell) == "string" then
            if type(second) == "string" then spell = spell .. "(" .. second .. ")" end
            id = known(spell)
        end
        if id then return span(id) end
    end
    C_SpellBook = C_SpellBook or {}
    local function book_item(slot, bank)
        slot = tonumber(slot)
        if not slot then return nil end
        if bank == 1 or bank == "pet" then
            local name, rank = GetSpellName(slot, "pet")
            return name and known(rank and rank ~= "" and name .. "(" .. rank .. ")" or name)
        end
        return __classicapi_book_spell(slot)
    end
    C_SpellBook.GetSpellBookItemLossOfControlCooldownInfo = function(slot, bank, buf)
        local id = book_item(slot, bank)
        if id then return info(id, buf) end
    end
    C_SpellBook.GetSpellBookItemLossOfControlCooldownDuration = function(slot, bank)
        local id = book_item(slot, bank)
        if id then local _, duration = span(id) return duration end
    end
end

-- The quest cache (ui/links.rs): RequestLoadQuestByID asks for a quest as the quest log does,
-- and QUEST_DATA_LOAD_RESULT(questID, true) fires when it lands (at once when it is cached);
-- the rest are pure probes of the cache.
function C_QuestLog.RequestLoadQuestByID(id)
    if __classicapi_quest_request(id, true) then
        __classicapi_fire("QUEST_DATA_LOAD_RESULT", id, true)
    end
end
function C_QuestLog.IsQuestDataCachedByID(id)
    return (__classicapi_quest_cached(id))
end
function C_QuestLog.GetNumQuestObjectives(id)
    local _, n = __classicapi_quest_cached(id)
    return n
end
function C_QuestLog.GetQuestDetails(id)
    return __classicapi_quest_details(id)
end
do
    local inLog = C_QuestLog.GetTitleForQuestID
    function C_QuestLog.GetTitleForQuestID(id)
        local _, _, title = __classicapi_quest_cached(id)
        if title then return title end
        if inLog then return inLog(id) end
    end
end

-- GetQuestLogLeaderBoardID(objectiveIndex[, questIndex]) -> id, kind (quest/LeaderBoard.cpp):
-- the leaderboard's creature, object or item; nothing for the event or reputation line.
function GetQuestLogLeaderBoardID(obj, questIndex)
    if type(obj) ~= "number" then
        error("Usage: GetQuestLogLeaderBoardID(objectiveIndex [, questIndex])", 2)
    end
    obj = math.floor(obj)
    if obj < 1 then return end
    local row = type(questIndex) == "number" and questIndex or GetQuestLogSelection()
    local id = row and row > 0 and C_QuestLog.GetQuestIDForLogIndex(row)
    if not id or id <= 0 then return end
    return __classicapi_leaderboard(id, obj)
end
