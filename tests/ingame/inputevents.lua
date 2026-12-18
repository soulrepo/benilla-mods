-- Player and input events: PLAYER_STARTED/STOPPED_MOVING (player/InputEvents.cpp),
-- PLAYER_MOUNT_DISPLAY_CHANGED, MAP_EXPLORATION_UPDATED and UI_SCALE_CHANGED.

-- The movement and look pairs read the look sample's input word, which a test client (capture
-- mode) does not run: they are not tested here.

test("a mount display change fires PLAYER_MOUNT_DISPLAY_CHANGED", {
    function() listen("PLAYER_MOUNT_DISPLAY_CHANGED") end,
    mark(),
    gm_at("player", ".modify mount 2402 1"),
    expect("on", "PLAYER_MOUNT_DISPLAY_CHANGED", nil, 5),
    function(c) need("mounting fired it", c.on ~= nil) end,
    mark(),
    gm_at("player", ".dismount"),
    expect("off", "PLAYER_MOUNT_DISPLAY_CHANGED", nil, 5),
    function(c) check("dismounting fired it", c.off ~= nil) end,
})

test("exploring fires MAP_EXPLORATION_UPDATED", {
    function(c)
        listen("MAP_EXPLORATION_UPDATED", "WORLD_MAP_UPDATE")
        c.before = table.getn(C_MapExplorationInfo.GetExploredMapTextures(12) or {})
    end,
    gm_at("player", ".explorecheat 0"),
    wait(2),
    mark(),
    gm_at("player", ".explorecheat 1"),
    expect("x", "MAP_EXPLORATION_UPDATED", nil, 8),
    function(c)
        c.after = table.getn(C_MapExplorationInfo.GetExploredMapTextures(12) or {})
        -- The server leaves the bits alone once the character has explored everything (the cheat
        -- rewrites only what changes); then there is nothing to fire on.
        if c.x == nil and c.before == c.after then
            info("the explored bits did not change; nothing to test")
            return
        end
        check("it came", c.x ~= nil, { c.before, c.after })
    end,
    gm_at("player", ".explorecheat 0"),
})

test("a uiScale change fires DISPLAY_SIZE_CHANGED then UI_SCALE_CHANGED, once each", {
    function(c)
        listen("DISPLAY_SIZE_CHANGED", "UI_SCALE_CHANGED")
        c.old = { GetCVar("useUiScale"), GetCVar("uiScale") }
        SetCVar("useUiScale", "1")
    end,
    wait(0.3),
    mark(),
    function() SetCVar("uiScale", GetCVar("uiScale") == "0.9" and "0.8" or "0.9") end,
    wait(0.5),
    function(c)
        local d, u = events_since(c.t, "DISPLAY_SIZE_CHANGED"), events_since(c.t, "UI_SCALE_CHANGED")
        check_eq("one DISPLAY_SIZE_CHANGED", table.getn(d), 1)
        check_eq("one UI_SCALE_CHANGED", table.getn(u), 1)
        check("in that order", d[1] and u[1] and d[1].time <= u[1].time)
        SetCVar("uiScale", c.old[2]); SetCVar("useUiScale", c.old[1])
    end,
})
