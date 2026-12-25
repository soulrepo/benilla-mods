-- The Interact Key (ClassicAPI's soft interact): C_PlayerInteractionManager.InteractUnit and the
-- INTERACTTARGET / INTERACTMOUSEOVER binding bodies. The app picks the soft-interact object each
-- frame from the SoftTargetInteract* CVars and carries the interaction out.

C_PlayerInteractionManager = C_PlayerInteractionManager or {}
local M = C_PlayerInteractionManager

-- InteractUnit(token): "softinteract" / "anyinteract" the soft-interact object (anyinteract falls
-- back to the target), "mouseover" the unit under the cursor; any other unit token, guid or name of
-- a unit nearby is right-clicked itself (unit/Interact.cpp).
local function interact(token, exact, loose)
    local lower = string.lower(token)
    if lower == "anyleftinteract" then return false end
    -- A loose interaction through a soft token says so first, once it names an object.
    if loose and (string.find(lower, "^soft") or string.find(lower, "^any")) and UnitGUID(lower) then
        __classicapi_fire("PLAYER_SOFT_TARGET_INTERACTION")
    end
    if lower == "mouseover" then
        __classicapi_interact(2)
        return UnitExists("mouseover") ~= nil
    elseif lower == "softinteract" or lower == "anyinteract" then
        __classicapi_interact(1)
        return UnitGUID(lower) ~= nil
    end
    if string.find(token, "^0[xX]%x+$") then return __classicapi_interact_guid(token) end
    local guid = UnitGUID(token)
    if not guid then
        local unit = UnitTokenFromName(token, exact)
        guid = unit and (string.find(unit, "^0x") and unit or UnitGUID(unit))
    end
    return __classicapi_interact_guid(guid)
end
M.InteractUnit = function(token, exact, loose)
    if type(token) ~= "string" and type(token) ~= "number" then
        error("Usage: C_PlayerInteractionManager.InteractUnit(unit[, exactMatch[, looseTargeting]])", 2)
    end
    return interact(tostring(token), exact, loose == nil or (loose and loose ~= 0))
end
function InteractUnit(token, exact)
    if type(token) ~= "string" and type(token) ~= "number" then
        error("Usage: InteractUnit(unitToken[, exactMatch])", 2)
    end
    return interact(tostring(token), exact, false) and 1 or nil
end

function ClassicAPI_InteractTarget() M.InteractUnit("anyinteract") end
function ClassicAPI_InteractMouseover() M.InteractUnit("mouseover") end

BINDING_HEADER_CLASSICAPI = BINDING_HEADER_CLASSICAPI or "ClassicAPI"
BINDING_NAME_INTERACTTARGET = BINDING_NAME_INTERACTTARGET or "Interact With Target"
BINDING_NAME_INTERACTMOUSEOVER = BINDING_NAME_INTERACTMOUSEOVER or "Interact With Mouseover"

-- UnitGUID("softinteract") and friends.
local UnitGUID_stock = UnitGUID
if UnitGUID_stock then
    UnitGUID = function(unit)
        if type(unit) == "string" then
            local u = string.lower(unit)
            if u == "softinteract" then return __classicapi_soft_interact() end
            if u == "anyinteract" then return __classicapi_soft_interact() or UnitGUID_stock("target") end
            if u == "softenemy" then return __classicapi_soft_unit("enemy") end
            if u == "softfriend" then return __classicapi_soft_unit("friend") end
            if u == "anyenemy" then return __classicapi_soft_unit("enemy") or UnitGUID_stock("target") end
            if u == "anyfriend" then return __classicapi_soft_unit("friend") or UnitGUID_stock("target") end
        end
        return UnitGUID_stock(unit)
    end
end

-- The soft-target icons (SoftTargetIconEnemy / Friend / Interact): the cursor image the mouse
-- would show over the object, above it. The plain pointer and other low-priority images show
-- only with SoftTargetLowPriorityIcons. One object gets one icon, enemy before friend before
-- interact.
do
    local CVAR = { "SoftTargetIconEnemy", "SoftTargetIconFriend", "SoftTargetIconInteract" }
    local LOW = { Point = true, Inspect = true }
    local holder = CreateFrame("Frame", nil, UIParent)
    holder:SetAllPoints(UIParent)
    holder:SetFrameStrata("BACKGROUND")
    local icons = {}
    for i = 1, 3 do
        local t = holder:CreateTexture(nil, "OVERLAY")
        t:Hide()
        icons[i] = t
    end
    local prevUsed = 0
    holder:SetScript("OnUpdate", function()
        local list = __classicapi_soft_icons()
        if not list or not list[1] then
            if prevUsed > 0 then
                for i = 1, prevUsed do icons[i]:Hide() end
                prevUsed = 0
            end
            return
        end
        if not UIParent then return end
        local low = GetCVar("SoftTargetLowPriorityIcons") == "1"
        local size = tonumber(GetCVar("SoftTargetNameplateSize") or "") or 19
        if size <= 0 then size = 19 end
        local w, h = UIParent:GetWidth(), UIParent:GetHeight()
        local used, seen = 0, {}
        for _, icon in ipairs(list) do
            local key = math.floor(icon.x * 10000) .. ":" .. math.floor(icon.y * 10000)
            local base = string.gsub(icon.stem, "^Unable", "")
            if GetCVar(CVAR[icon.side]) == "1" and not seen[key] and (low or not LOW[base]) then
                seen[key] = true
                used = used + 1
                local t = icons[used]
                t:SetTexture("Interface\\Cursor\\" .. icon.stem)
                t:SetWidth(size)
                t:SetHeight(size)
                t:ClearAllPoints()
                t:SetPoint("BOTTOM", UIParent, "BOTTOMLEFT", icon.x * w, icon.y * h)
                t:Show()
            end
        end
        for i = used + 1, prevUsed do icons[i]:Hide() end
        prevUsed = used
    end)
end
