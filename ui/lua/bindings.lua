-- Direct-action bindings (src/bindings/Command.cpp): what a SPELL, ITEM or MACRO binding does, on
-- the key's release. CLICK is the host's (bindings.rs).
-- Modified clicks (src/bindings/ModifiedClick.cpp): actions bound to a modifier set and a mouse
-- button per binding set. Unlike the DLL's, a saved set lasts the session: benilla's bindings file
-- has no line for them.

local strfind, strsub, strupper, strlen = string.find, string.sub, string.upper, string.len
local floor = math.floor

-- The target 4.3.4 picks: you for SELFCAST, your focus for FOCUSCAST, else none.
local function modified_target()
    if IsModifiedClick("SELFCAST") then return "player" end
    if IsModifiedClick("FOCUSCAST") and UnitExists("focus") then return "focus" end
end

function __classicapi_direct(kind, what)
    if kind == "SPELL" then
        local unit = modified_target()
        if unit then CastSpellByName(what, unit) else CastSpellByName(what) end
    elseif kind == "ITEM" then
        C_Item.UseItemByName(what, modified_target())
    elseif kind == "MACRO" then
        __classicapi_macros.saved(what, "LeftButton")
    end
end

------------------------------------------------------------------------------------------------

-- The DLL's Bindings.xml, in order.
local ACTIONS = {
    { "SELFCAST", "ALT" }, { "FOCUSCAST", "NONE" }, { "MOUSEOVERCAST", "NONE" },
    { "AUTOLOOTTOGGLE", "SHIFT" }, { "MAILAUTOLOOTTOGGLE", "SHIFT" }, { "STICKYCAMERA", "CTRL" },
    { "CHATLINK", "SHIFT-BUTTON1" }, { "DRESSUP", "CTRL-BUTTON1" },
    { "SOCKETITEM", "SHIFT-BUTTON2" }, { "SPLITSTACK", "SHIFT" }, { "PICKUPACTION", "SHIFT" },
    { "PICKUPITEM", "SHIFT" }, { "COMPAREITEMS", "SHIFT" }, { "OPENALLBAGS", "SHIFT" },
    { "QUESTWATCHTOGGLE", "SHIFT" }, { "TOKENWATCHTOGGLE", "SHIFT" }, { "SHOWITEMFLYOUT", "ALT" },
    { "SHOWMULTICASTFLYOUT", "ALT" }, { "TRADESEARCHADD", "SHIFT" },
}

-- A modifier set is { left shift, right shift, left ctrl, right ctrl, left alt, right alt }.
local NAMES = {
    { "LSHIFT", 1 }, { "RSHIFT", 2 }, { "SHIFT", 1, 2 }, { "LCTRL", 3 }, { "RCTRL", 4 },
    { "CTRL", 3, 4 }, { "LALT", 5 }, { "RALT", 6 }, { "ALT", 5, 6 },
}
local BUTTONS = { "LeftButton", "RightButton", "MiddleButton", "Button4", "Button5", "Button6",
    "Button7", "Button8", "Button9" }

-- The modifiers `text` opens with (nil for none) and what follows them.
local function parse_modifiers(text)
    local mods
    text = strupper(text)
    while text ~= "" do
        local matched
        for _, n in ipairs(NAMES) do
            if strsub(text, 1, strlen(n[1])) == n[1] then
                mods = mods or {}
                mods[n[2]] = true
                if n[3] then mods[n[3]] = true end
                text = strsub(text, strlen(n[1]) + 1)
                matched = true
                break
            end
        end
        if not matched then break end
        if strsub(text, 1, 1) == "-" then text = strsub(text, 2) end
    end
    return mods, text
end

-- { mods, button }, nil for a binding that does not parse.
local function parse_binding(binding)
    if not binding or binding == "" or strupper(binding) == "NONE" then return {} end
    local mods, rest = parse_modifiers(binding)
    local _, _, index, after = strfind(rest, "^BUTTON(%d)(.*)$")
    if index then rest = after end
    if rest ~= "" then return nil end
    return { mods = mods, button = index and tonumber(index) }
end

local function binding_text(data)
    if not data.mods and not data.button then return "NONE" end
    local out, mods = "", data.mods or {}
    for _, s in ipairs({ { 5, "ALT-" }, { 3, "CTRL-" }, { 1, "SHIFT-" } }) do
        local left, right = mods[s[1]], mods[s[1] + 1]
        if left and right then out = out .. s[2]
        elseif left then out = out .. "L" .. s[2]
        elseif right then out = out .. "R" .. s[2] end
    end
    if data.button then return out .. "BUTTON" .. data.button end
    return strsub(out, 1, -2)
end

-- name -> data for the live set, the defaults and the two saved sets.
local defaults, by_name = {}, {}
for _, a in ipairs(ACTIONS) do
    by_name[a[1]] = true
    defaults[a[1]] = parse_binding(a[2])
end
local function copy(set)
    local out = {}
    for k, v in pairs(set) do out[k] = v end
    return out
end
local live, saved = copy(defaults), {}

local load, save = LoadBindings, SaveBindings
function LoadBindings(set)
    load(set)
    set = tonumber(set) or 0
    live = copy(set >= 2 and (saved[2] or saved[1]) or set >= 1 and saved[1] or defaults)
end
function SaveBindings(set)
    save(set)
    set = floor(tonumber(set) or 0)
    saved[set] = copy(live)
    if set == 1 then saved[2] = nil end
end

-- Each physical modifier key; one whose kind reads as up (a direct action's own) is up.
local function held()
    local keys, out = __classicapi_keys(), {}
    for i, down in ipairs({ IsShiftKeyDown, IsControlKeyDown, IsAltKeyDown }) do
        if down() then
            local pair = math.mod(floor(keys / 4 ^ (i - 1)), 4)
            local left = math.mod(pair, 2) == 1
            out[i * 2 - 1] = left or pair == 0
            out[i * 2] = pair >= 2
        end
    end
    return out
end

local function is_active(data, keys)
    if data.mods then
        local any
        for key in pairs(data.mods) do any = any or keys[key] end
        if not any then return false end
        if not data.button then return true end
    elseif not data.button then
        return false
    end
    local clicked = GetMouseButtonClicked()
    return clicked == nil or clicked == BUTTONS[data.button]
end

-- IsModifiedClick([action]): 1 when the action's keys and button are held, or the modifiers a name
-- like "SHIFT" or "LCTRL" lists; with no argument, for any modifier or any action's click.
function IsModifiedClick(action)
    local keys = held()
    if type(action) == "string" or type(action) == "number" then
        local mods = parse_modifiers(tostring(action))
        if not mods then
            local data = live[strupper(tostring(action))]
            return data and is_active(data, keys) and 1 or nil
        end
        for left = 1, 5, 2 do
            local l, r = mods[left], mods[left + 1]
            if (l or r) and not (l and keys[left] or r and keys[left + 1]) then return nil end
        end
        return 1
    end
    if next(keys) then return 1 end
    for _, data in pairs(live) do
        if is_active(data, keys) then return 1 end
    end
end

function GetNumModifiedClickActions() return table.getn(ACTIONS) end

function GetModifiedClickAction(index)
    index = tonumber(index)
    if not index then error("Usage: GetModifiedClickAction(index)", 2) end
    local a = ACTIONS[floor(index)]
    return a and a[1] or nil
end

function GetModifiedClick(action)
    if type(action) ~= "string" and type(action) ~= "number" then
        error('Usage: GetModifiedClick("action")', 2)
    end
    local data = live[strupper(tostring(action))]
    return data and binding_text(data) or nil
end

function SetModifiedClick(action, binding)
    if type(action) ~= "string" and type(action) ~= "number" then
        error('Usage: SetModifiedClick("action", "binding")', 2)
    end
    if type(binding) == "number" then binding = tostring(binding) end
    if type(binding) ~= "string" then binding = nil end
    local name = strupper(tostring(action))
    local data = by_name[name] and parse_binding(binding)
    if not data then
        error("SetModifiedClick(): Unknown action (" .. tostring(action) .. ") or binding ("
            .. tostring(binding or "(null)") .. ")", 2)
    end
    live[name] = data
end
