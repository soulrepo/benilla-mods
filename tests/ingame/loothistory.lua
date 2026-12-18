-- C_LootHistory (loot/History.cpp). A roll needs a group, which the solo rig has none of: these
-- check the store's surface and that a roll start out of a group adds nothing.

test("the loot history starts empty and keeps 10 items for 600 s", {
    function()
        check_eq("no items", C_LootHistory.GetNumItems(), 0)
        local n, s = C_LootHistory.GetExpiration()
        check_eq("10 items", n, 10)
        check_eq("600 s", s, 600)
        check_eq("no item 1", C_LootHistory.GetItem(1), nil)
    end,
})

test("a roll start while solo adds nothing", {
    function(c)
        listen("LOOT_HISTORY_FULL_UPDATE")
        c.t = GetTime()
        __classicapi_fire("CLASSICAPI_LOOT_RAW", "START", "0xF130000000000001", 0, 2589, 0, 0, false)
        check_eq("still empty", C_LootHistory.GetNumItems(), 0)
        check_eq("no FULL_UPDATE", table.getn(events_since(c.t, "LOOT_HISTORY_FULL_UPDATE")), 0)
    end,
})
