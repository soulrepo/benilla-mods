-- The action slots 1 to 360 and the cursor: action/Info.cpp, action/ExtendedApi.cpp,
-- cursor/Info.cpp, cursor/Changed.cpp.

local function is_number(v) return type(v) == "number" or (type(v) == "string" and tonumber(v) ~= nil) end

function GetActionInfo(slot)
    if not is_number(slot) then error("Usage: GetActionInfo(slot)", 2) end
    slot = math.floor(tonumber(slot))
    if slot < 1 or slot > 360 then return end
    local kind, id = __classicapi_action_word(slot)
    if kind == "spell" then return "spell", id, "spell" end
    if kind == "set" then
        local name = __classicapi_set_info(id)
        if name then return "equipmentset", name end
        return
    end
    if kind then return kind, id end
end

-- The plain link of an item the cursor or a slot only names.
local function link_of(id)
    local name, link, quality = GetItemInfo(id)
    if not name then return nil end
    if string.find(link, "^|c") then return link end
    local _, _, _, hex = GetItemQualityColor(quality)
    return hex .. "|Hitem:" .. id .. ":0:0:0|h[" .. name .. "]|h|r"
end

function GetCursorInfo()
    local kind, id, more = __classicapi_cursor()
    if not kind then return end
    if kind == 1 then
        local link = more or link_of(id)
        if link then return "item", id, link end
        return "item", id
    elseif kind == 2 then return "money", id
    elseif kind == 3 then return "spell", more, "spell", id
    elseif kind == 4 then return "petaction"
    elseif kind == 5 then return "merchant", id
    elseif kind == 7 then
        if id > 0 then return "macro", id end
    elseif kind == 9 then return "pet", id
    elseif kind == 12 then
        local name = __classicapi_set_info(id)
        if name then return "equipmentset", name end
    end
end

function CursorHasMacro() return __classicapi_cursor() == 7 end

-- CURSOR_CHANGED(isDefault, newCursorType, oldCursorType, oldCursorVirtualID): what the cursor
-- holds, compared once a frame.
CreateFrame("Frame"):SetScript("OnUpdate", function()
    local new, old, id = __classicapi_cursor_changed()
    if new then __classicapi_fire("CURSOR_CHANGED", new == 0 and 1 or nil, new, old, id) end
end)
