-- The functions ClassicAPI's own windows call that nothing above defines: callbacks
-- (event/Callback.cpp, event/FunctionContainer.cpp), record loads (creature/Info.cpp,
-- gameobject/Info.cpp, spell/Data.cpp), spell text, mounts, the player's display, cvar bits and the
-- small readers.

local function ns(name)
    local t = getglobal(name)
    if type(t) ~= "table" then t = {} setglobal(name, t) end
    return t
end
local function usage(text) error("Usage: " .. text, 3) end
local function is_number(v) return type(v) == "number" or (type(v) == "string" and tonumber(v) ~= nil) end

-- ── C_FunctionContainers ─────────────────────────────────────────────────────────────────────
-- A container holds a function until Cancel. Other fields may be set on it, the method names not.
local METHODS = {}
local FUNC = setmetatable({}, { __mode = "k" })   -- container -> { fn = the function until Cancel }
local container_mt = {
    __index = METHODS,
    __newindex = function(t, k, v)
        if METHODS[k] then error("Attempted to assign to read-only key " .. tostring(k), 2) end
        rawset(t, k, v)
    end,
}
local plain_tostring = tostring
container_mt.__tostring = function(t) return "LuaFunctionContainer: " .. (FUNC[t] and FUNC[t].address or "?") end

local function protected(fn, args, n)
    xpcall(function() fn(unpack(args, 1, n)) end, function(err) return geterrorhandler()(err) end)
end
function METHODS.Cancel(self)
    if not FUNC[self] then usage("callback:Cancel()") end
    FUNC[self].fn = nil
end
function METHODS.IsCancelled(self)
    if not FUNC[self] then usage("callback:IsCancelled()") end
    return FUNC[self].fn == nil
end
function METHODS.Invoke(self, ...)
    local held = FUNC[self]
    if not held then usage("callback:Invoke([args])") end
    if held.fn then protected(held.fn, arg, arg.n) end
end

local function container(fn)
    local c = {}
    local _, _, address = string.find(plain_tostring(c), ": *(.+)$")
    FUNC[c] = { fn = fn, address = address, owner = __classicapi_prof_owner and __classicapi_prof_owner() or 0 }
    return setmetatable(c, container_mt)
end
ns("C_FunctionContainers").CreateCallback = function(func)
    if type(func) ~= "function" then usage("C_FunctionContainers.CreateCallback(func)") end
    return container(func)
end

-- ── Event callbacks ──────────────────────────────────────────────────────────────────────────
-- Eight events take callbacks. A callback gets its owner (nil, or the frame) and the event's
-- values, after the frames' OnEvent handlers: the global ones first, then the frames'. A change
-- made while the event fires waits until the fire ends.
local REGISTRY = {}
for _, name in ipairs({ "MINIMAP_PING", "COMBAT_LOG_APPLY_FILTER_SETTINGS", "ENCOUNTER_STATE_CHANGED",
    "TOOLTIP_SHOW_ITEM_COMPARISON", "COMBAT_LOG_EVENT", "COMBAT_LOG_EVENT_UNFILTERED",
    "COMBAT_LOG_EVENT_INTERNAL_UNFILTERED", "COMBAT_LOG_REFILTER_ENTRIES" }) do
    REGISTRY[name] = { name = name, entries = {}, pending = {}, depth = 0 }
end
local function registry(name)
    return type(name) == "string" and REGISTRY[string.upper(name)] or nil
end

local UNITS = { player = 1, pet = 1, target = 1, mouseover = 1, npc = 1, focus = 1, vehicle = 1,
    softenemy = 1, softfriend = 1, softinteract = 1 }
local function unit_token(u)
    if type(u) ~= "string" then return nil end
    u = string.lower(u)
    local base = u
    while string.len(base) > 6 and string.sub(base, -6) == "target" do base = string.sub(base, 1, -7) end
    if UNITS[base] then return u end
    local _, _, kind, n = string.find(base, "^(%a+)(%d+)$")
    n = tonumber(n)
    if n and ((kind == "party" or kind == "partypet") and n >= 1 and n <= 4
        or (kind == "raid" or kind == "raidpet") and n >= 1 and n <= 40
        or kind == "nameplate" and n >= 1) then
        return u
    end
end

local function same(a, c, frame, unit) return a.c == c and a.frame == frame and a.unit == unit end
local function listen(r)
    if not r.listener then
        r.listener = CreateFrame("Frame")
        r.listener:SetScript("OnEvent", function(_, _, ...)
            local args, n = arg, arg.n
            -- A frame that registered after the listener has yet to hear this event: go to the end
            -- of the list, which the same walk still reaches.
            local hearing = { GetFramesRegisteredForEvent(r.name) }
            if hearing[table.getn(hearing)] ~= r.listener then
                r.listener:UnregisterEvent(r.name)
                r.listener:RegisterEvent(r.name)
                return
            end
            local unit = r.name == "MINIMAP_PING" and type(args[1]) == "string" and string.lower(args[1]) or nil
            r.depth = r.depth + 1
            local entries = r.entries
            for with_unit = 0, unit and 1 or 0 do
                for frames = 0, 1 do
                    for i = 1, table.getn(entries) do
                        local e = entries[i]
                        local fn = FUNC[e.c].fn
                        if fn and (e.frame ~= nil) == (frames == 1)
                            and ((with_unit == 0 and e.unit == nil) or (with_unit == 1 and e.unit == unit)) then
                            local owner = e.frame
                            local function run()
                                xpcall(function() fn(owner, unpack(args, 1, n)) end,
                                    function(err) return geterrorhandler()(err) end)
                            end
                            -- An addon's callback counts as that addon's time.
                            if FUNC[e.c].owner ~= 0 then
                                __classicapi_prof_run(FUNC[e.c].owner, run)
                            else
                                run()
                            end
                        end
                    end
                end
            end
            r.depth = r.depth - 1
            if r.depth == 0 then
                local ops = r.pending
                r.pending = {}
                for i = 1, table.getn(ops) do ops[i]() end
            end
        end)
    end
    if table.getn(r.entries) > 0 then
        r.listener:RegisterEvent(r.name)
    else
        r.listener:UnregisterEvent(r.name)
    end
end
local function change(r, op)
    if r.depth > 0 then table.insert(r.pending, op) else op() end
end
local function add(r, c, frame, unit)
    change(r, function()
        for i = 1, table.getn(r.entries) do
            if same(r.entries[i], c, frame, unit) then return end
        end
        table.insert(r.entries, { c = c, frame = frame, unit = unit })
        listen(r)
    end)
end
local function remove(r, match)
    change(r, function()
        for i = table.getn(r.entries), 1, -1 do
            if match(r.entries[i]) then table.remove(r.entries, i) end
        end
        if table.getn(r.entries) == 0 then listen(r) end
    end)
end
local function callback_arg(cb)
    if type(cb) == "function" then return container(cb) end
    return FUNC[cb or 0] and cb or nil
end

local function global_form(fname, verb, adds, with_unit)
    return function(event, cb, unit)
        local r = registry(event)
        local function unknown()
            error(fname .. " Attempt to " .. verb .. " unknown event \"" .. tostring(event or "") .. "\"", 3)
        end
        if not r or (with_unit and r.name ~= "MINIMAP_PING") then unknown() end
        local c = callback_arg(cb)
        if not c then error("bad argument #2 to `" .. fname .. "' (invalid callback)", 2) end
        local token
        if with_unit then
            token = unit_token(unit)
            if not token then unknown() end
        end
        if adds then
            add(r, c, nil, token)
        else
            remove(r, function(e) return same(e, c, nil, token) end)
        end
        return true
    end
end
RegisterEventCallback = global_form("RegisterEventCallback", "register", true, false)
UnregisterEventCallback = global_form("UnregisterEventCallback", "register", false, false)
RegisterUnitEventCallback = global_form("RegisterUnitEventCallback", "register", true, true)
UnregisterUnitEventCallback = global_form("UnregisterUnitEventCallback", "unregister", false, true)
ns("C_EventUtils").IsCallbackEvent = function(event)
    if type(event) ~= "string" then usage("local isCallbackEvent = C_EventUtils.IsCallbackEvent(eventName)") end
    return registry(event) ~= nil
end

-- frame:RegisterEventCallback / RegisterUnitEventCallback. UnregisterEvent and
-- UnregisterAllEvents drop the frame's callbacks too, wrapped on the frames that have any.
local HOOKED = setmetatable({}, { __mode = "k" })
local function watch_unregister(frame)
    if HOOKED[frame] then return end
    HOOKED[frame] = true
    local one, all = frame.UnregisterEvent, frame.UnregisterAllEvents
    local function drop(r) remove(r, function(e) return e.frame == frame end) end
    frame.UnregisterEvent = function(self, event)
        local r = registry(event)
        if r then drop(r) end
        return one(self, event)
    end
    frame.UnregisterAllEvents = function(self)
        for _, r in pairs(REGISTRY) do drop(r) end
        return all(self)
    end
end
local function frame_form(fname, with_unit)
    return function(self, event, cb, unit)
        local r = registry(event)
        local known = r and (not with_unit or r.name == "MINIMAP_PING")
        local c = callback_arg(cb)
        if known and not c then error("bad argument #3 to `" .. fname .. "' (invalid callback)", 2) end
        local token = with_unit and unit_token(unit) or nil
        if not known or (with_unit and not token) then
            error((self:GetName() or self:GetObjectType()) .. ":" .. fname
                .. "(): Attempt to register unknown event \"" .. tostring(event or "") .. "\"", 2)
        end
        add(r, c, self, token)
        watch_unregister(self)
        return true
    end
end
do
    local register, register_unit = frame_form("RegisterEventCallback", false), frame_form("RegisterUnitEventCallback", true)
    local done = {}
    for _, kind in ipairs({ "Frame", "Button", "CheckButton", "Slider", "StatusBar", "EditBox", "ScrollFrame",
        "ScrollingMessageFrame", "MessageFrame", "SimpleHTML", "Model", "PlayerModel", "DressUpModel",
        "TabardModel", "GameTooltip", "Cooldown", "ColorSelect", "Minimap", "MovieFrame" }) do
        local ok, f = pcall(CreateFrame, kind)
        local mt = ok and f and getmetatable(f)
        local m = mt and mt.__index
        if type(m) == "table" and not done[m] then
            done[m] = true
            m.RegisterEventCallback = m.RegisterEventCallback or register
            m.RegisterUnitEventCallback = m.RegisterUnitEventCallback or register_unit
        end
        if ok and f and f.Hide then f:Hide() end
    end
end

-- ── Record loads ─────────────────────────────────────────────────────────────────────────────
-- true once accepted; a record the client holds answers with its event at once.
local function request(kind, event)
    return function(id)
        if not is_number(id) then return false end
        id = math.floor(tonumber(id))
        if id <= 0 then return false end
        if __classicapi_load(kind, id, true) then __classicapi_fire(event, id, true) end
        return true
    end
end
ns("C_CreatureInfo").RequestLoadCreatureByID = request("creature", "CREATURE_DATA_LOAD_RESULT")
ns("C_GameObjectInfo").RequestLoadGameObjectByID = request("object", "GAMEOBJECT_DATA_LOAD_RESULT")

-- ── C_Spell ──────────────────────────────────────────────────────────────────────────────────
-- Every spell is in the client's own table, so a load answers inside the call.
do
    local S = ns("C_Spell")
    local function known(spell) return (__classicapi_spell_text(spell)) ~= nil end
    S.DoesSpellExist = function(spell)
        if type(spell) ~= "number" and type(spell) ~= "string" then
            usage("local spellExists = C_Spell.DoesSpellExist(spellIdentifier)")
        end
        return known(spell)
    end
    S.IsSpellDataCached = function(spell)
        if type(spell) ~= "number" and type(spell) ~= "string" then
            usage("local isCached = C_Spell.IsSpellDataCached(spellIdentifier)")
        end
        return known(spell)
    end
    S.RequestLoadSpellData = function(spell)
        if type(spell) ~= "number" and type(spell) ~= "string" then
            usage("C_Spell.RequestLoadSpellData(spellIdentifier)")
        end
        local id = __classicapi_spell_text(spell)
        __classicapi_fire("SPELL_DATA_LOAD_RESULT", id or tonumber(spell) or 0, id ~= nil)
    end
    S.GetSpellDescription = function(spell)
        local _, text = __classicapi_spell_text(spell)
        return text
    end
    S.GetSpellDescriptionForItemLocation = function(spell, loc)
        local is_location = type(loc) == "table"
            and (loc.bagID and loc.slotIndex or loc.equipmentSlotIndex or loc.GetBagAndSlot)
        if not is_location then
            usage("local description = C_Spell.GetSpellDescriptionForItemLocation(spellIdentifier, itemLocation)")
        end
        return S.GetSpellDescription(spell)
    end
end

-- CancelSpellByName(name): the first of the player's auras with that name, "Name(Rank 3)" naming
-- any rank, buffs before debuffs as the slots go.
function CancelSpellByName(name)
    if type(name) ~= "string" or name == "" then return end
    local paren = string.find(name, "(", 1, true)
    if paren then name = string.sub(name, 1, paren - 1) end
    name = string.lower(name)
    for _, filter in ipairs({ "HELPFUL", "HARMFUL" }) do
        local i = 1
        while true do
            local aura = C_UnitAuras.GetAuraDataByIndex("player", i, filter)
            if not aura then break end
            if aura.name and string.lower(aura.name) == name then
                CancelUnitBuff("player", i, filter)
                return
            end
            i = i + 1
        end
    end
end

-- ── C_MountJournal ───────────────────────────────────────────────────────────────────────────
-- A mount's ID is its spell ID: 1.12 has no mount table.
do
    local J = ns("C_MountJournal")
    local ROWS = { [25863] = { 230, 44 }, [26655] = { 230, 44 }, [25953] = { 241, 44 }, [26054] = { 241, 44 },
        [26055] = { 241, 44 }, [26056] = { 241, 44 }, [30174] = { 231, 4 } }
    J.GetMountFromSpell = function(spell) return (__classicapi_mount(spell, false)) end
    J.GetMountFromItem = function(item)
        if not is_number(item) then usage("local mountID = C_MountJournal.GetMountFromItem(itemID)") end
        local _, spell = C_Item.GetItemSpell(tonumber(item))
        return spell and (__classicapi_mount(spell, false)) or nil
    end
    J.GetMountInfoExtraByID = function(mount)
        if not is_number(mount) then
            usage("local creatureDisplayInfoID, description, source, isSelfMount, mountTypeID, uiModelSceneID, animID, spellVisualKitID = C_MountJournal.GetMountInfoExtraByID(mountID)")
        end
        local id, display = __classicapi_mount(tonumber(mount), true)
        if not id then return end
        local row = ROWS[id]
        return display, C_Spell.GetSpellDescription(id) or "", "", false, row and row[1] or 230,
            row and row[2] or 4, 91, 0
    end
end

-- ── The player's body ────────────────────────────────────────────────────────────────────────
do
    local P = ns("C_PlayerInfo")
    P.GetDisplayID = function() return (__classicapi_body()) end
    P.GetNativeDisplayID = function()
        local _, native = __classicapi_body()
        return native
    end
    P.IsDisplayRaceNative = function()
        local _, _, race = __classicapi_body()
        return race
    end
    -- GetSheathState() -> 1 nothing drawn, 2 melee, 3 ranged.
    function GetSheathState()
        local _, _, _, sheath = __classicapi_body()
        return sheath + 1
    end
end

-- ── Cvar bits ────────────────────────────────────────────────────────────────────────────────
do
    local C = ns("C_CVar")
    local function value(name, index)
        if type(name) ~= "string" or not is_number(index) then return end
        index = math.floor(tonumber(index))
        if index < 1 or index > 64 then return end
        local ok, v = pcall(GetCVar, name)
        if ok and v ~= nil then return tostring(v), index end
    end
    C.GetCVarBitfield = function(name, index)
        local v, i = value(name, index)
        if not v then return nil end
        return __classicapi_bit(v, i)
    end
    C.SetCVarBitfield = function(name, index, on)
        local v, i = value(name, index)
        if not v or __classicapi_cvar_read_only(name) then return false end
        local after = __classicapi_bit(v, i, on and true or false)
        if after ~= v then SetCVar(name, after) end
        return true
    end
end

-- ── Small readers ────────────────────────────────────────────────────────────────────────────
ns("C_Glue").IsOnGlueScreen = function() return false end
ns("C_ColorUtil").WrapTextInColorCode = C_ColorUtil.WrapTextInColorCode or function(text, code)
    return "|c" .. tostring(code) .. tostring(text) .. "|r"
end
Enum.BindingSet = Enum.BindingSet or { Default = 0, Account = 1, Character = 2, Current = 3 }

-- GetCursorDelta() -> how far the cursor moved since the last frame, sampled once the first call
-- has asked for it.
do
    local sampler, x, y, dx, dy
    function GetCursorDelta()
        if not sampler then
            sampler, dx, dy = CreateFrame("Frame"), 0, 0
            x, y = GetCursorPosition()
            sampler:SetScript("OnUpdate", function()
                local nx, ny = GetCursorPosition()
                dx, dy, x, y = nx - x, ny - y, nx, ny
            end)
        end
        return dx, dy
    end
end

-- SetErrorCallstackHeight([height]): the height an error handler's caller sets around it
-- (baselib/ErrorCallstack.cpp); nil clears it.
do
    local set
    function SetErrorCallstackHeight(height)
        if height == nil then set = nil return end
        if not is_number(height) then
            error("bad argument #1 to `SetErrorCallstackHeight' (outside of expected range -2147483648 to 2147483647 - Usage: SetErrorCallstackHeight([height]))", 2)
        end
        height = tonumber(height)
        set = height < 0 and math.ceil(height) or math.floor(height)
    end
    function GetErrorCallstackHeight() return set end
end
