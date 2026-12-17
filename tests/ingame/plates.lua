-- Nameplates (nameplate/Events.cpp, unit/TokenEvents.cpp): NAME_PLATE_CREATED once per plate
-- frame, NAME_PLATE_UNIT_ADDED / _REMOVED with a "nameplateN" token, and the unit's events fired
-- for that token too.

-- What a REMOVED handler sees while it runs: the token still names the unit and its plate.
local removed_seen = {}
local watcher = CreateFrame("Frame")
watcher:RegisterEvent("NAME_PLATE_UNIT_REMOVED")
watcher:SetScript("OnEvent", function()
    local plate = C_NamePlate.GetNamePlateForUnit(arg1)
    table.insert(removed_seen, { token = arg1, guid = UnitGUID(arg1), plate = plate })
end)

local function added_for(c, guid)
    for _, e in ipairs(events_since(c.t, "NAME_PLATE_UNIT_ADDED")) do
        if UnitGUID(e.args[1]) == guid then return e.args[1] end
    end
end

test("a plate's unit is added with a nameplateN token, and its frame is created once", {
    function() listen("NAME_PLATE_CREATED", "NAME_PLATE_UNIT_ADDED", "NAME_PLATE_UNIT_REMOVED", "UNIT_HEALTH") end,
    function() HideNameplates() return 0.3 end,
    target_mob(),
    function() ClearTarget() return 0.3 end,
    mark(),
    function() ShowNameplates() return 0.5 end,
    function(c)
        c.token = added_for(c, c.mob)
        need("ADDED names the mob", c.token ~= nil, events_since(c.t, "NAME_PLATE_UNIT_ADDED"))
        check("the token is nameplateN", string.find(c.token, "^nameplate%d+$") ~= nil, c.token)
        check_eq("UnitName(token)", UnitName(c.token), MOB.name)
        check("UnitHealth(token)", (UnitHealth(c.token) or 0) > 0, UnitHealth(c.token))
        check("UnitExists(token)", UnitExists(c.token) ~= nil)
        c.plate = C_NamePlate.GetNamePlateForUnit(c.token)
        need("GetNamePlateForUnit(token) is a frame", type(c.plate) == "table" and c.plate.GetObjectType ~= nil, c.plate)
        check("GetNamePlateForGUID agrees", C_NamePlate.GetNamePlateForGUID(c.mob) == c.plate)
        local created = false
        for _, e in ipairs(events_since(0, "NAME_PLATE_CREATED")) do
            if e.args[1] == c.plate then created = true end
        end
        check("CREATED handed over that frame", created)
        local found = false
        for _, f in ipairs({ WorldFrame:GetChildren() }) do
            if f == c.plate then found = true end
        end
        check("the frame is a WorldFrame child", found)
    end,
    -- The mob's health change fires UNIT_HEALTH for its nameplate token, no other token naming it.
    mark("h"),
    function(c) TargetUnit(c.mob) return 0.3 end,
    function() gm(".damage 30") return 0.3 end,
    function() ClearTarget() return 0.3 end,
    function(c)
        local seen = false
        for _, e in ipairs(events_since(c.h, "UNIT_HEALTH")) do
            if e.args[1] == c.token then seen = true end
        end
        check("UNIT_HEALTH fired for " .. tostring(c.token), seen, events_since(c.h, "UNIT_HEALTH"))
    end,
    -- Hiding the plates removes the unit: the handler still sees it under the token.
    mark("r"),
    function() removed_seen = {} HideNameplates() return 0.5 end,
    function(c)
        local hit
        for _, r in ipairs(removed_seen) do
            if r.token == c.token then hit = r end
        end
        need("REMOVED fired for " .. tostring(c.token), hit ~= nil, removed_seen)
        check_eq("the token names the unit inside REMOVED", hit.guid, c.mob)
        check("GetNamePlateForUnit answers inside REMOVED", hit.plate == c.plate, hit.plate)
        check("the token is free afterwards", UnitExists(c.token) == nil, UnitGUID(c.token))
    end,
    -- Shown again: ADDED again, and no second CREATED for a frame already introduced.
    mark("s"),
    function(c) c.t = GetTime() ShowNameplates() return 0.5 end,
    function(c)
        check("ADDED again", added_for(c, c.mob) ~= nil, events_since(c.s, "NAME_PLATE_UNIT_ADDED"))
        local again = 0
        for _, e in ipairs(events_since(c.s, "NAME_PLATE_CREATED")) do
            if e.args[1] == c.plate then again = again + 1 end
        end
        check_eq("no second CREATED for that frame", again, 0)
    end,
    function() HideNameplates() end,
})
