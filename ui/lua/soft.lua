-- The Interact Key (ClassicAPI's soft interact): C_PlayerInteractionManager.InteractUnit and the
-- INTERACTTARGET / INTERACTMOUSEOVER binding bodies. The app picks the soft-interact object each
-- frame from the SoftTargetInteract* CVars and carries the interaction out.

C_PlayerInteractionManager = C_PlayerInteractionManager or {}
local M = C_PlayerInteractionManager

-- InteractUnit(token): "softinteract" / "anyinteract" the soft-interact object (anyinteract falls
-- back to the target), "mouseover" the unit under the cursor. Other tokens: the target.
M.InteractUnit = function(token)
    token = string.lower(token or "")
    if token == "mouseover" then
        __classicapi_interact(2)
    else
        __classicapi_interact(1)
    end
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
