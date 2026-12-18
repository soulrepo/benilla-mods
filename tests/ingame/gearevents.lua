-- Gear and bag events: BAG_NEW_ITEMS_UPDATED / C_NewItems (item/NewItems.cpp), BAG_UPDATE_DELAYED,
-- PLAYER_EQUIPMENT_CHANGED, WEAPON_SLOT_CHANGED and UPDATE_INVENTORY_DURABILITY
-- (player/Equipment.cpp).

local DAGGER = 35  -- Bent Staff, which a mage can wield

local function find(id, new)
    for bag = 0, 4 do
        for slot = 1, GetContainerNumSlots(bag) do
            local link = GetContainerItemLink(bag, slot)
            if link and string.find(link, "item:" .. id .. ":") and (not new or C_NewItems.IsNewItem(bag, slot)) then
                return bag, slot
            end
        end
    end
end

test("an item given is new, and equipping it fires the equipment events", {
    function() listen("BAG_NEW_ITEMS_UPDATED", "BAG_UPDATE_DELAYED", "BAG_UPDATE", "PLAYER_EQUIPMENT_CHANGED",
        "WEAPON_SLOT_CHANGED", "UPDATE_INVENTORY_DURABILITY", "UNIT_INVENTORY_CHANGED", "UI_ERROR_MESSAGE") end,
    -- Clear the main hand and the bags of any staff an earlier run left.
    function() PickupInventoryItem(16); if CursorHasItem() then PutItemInBackpack() end end,
    wait(1.0),
    function()
        C_NewItems.ClearAll()
        if GetItemCount(DAGGER) > 0 then gm(".additem " .. DAGGER .. " -" .. GetItemCount(DAGGER)) end
    end,
    wait(0.5),
    mark(),
    gm_at("player", ".additem " .. DAGGER),
    expect("new", "BAG_NEW_ITEMS_UPDATED", nil, 5),
    wait(0.5),
    function(c)
        need("BAG_NEW_ITEMS_UPDATED came", c.new ~= nil)
        local bag, slot = find(DAGGER, true)
        need("C_NewItems marks a dagger's slot", bag ~= nil)
        local ups = events_since(c.t, "BAG_UPDATE")
        local delayed = events_since(c.t, "BAG_UPDATE_DELAYED")
        check("BAG_UPDATE_DELAYED came after the last bag update", table.getn(delayed) >= 1
            and delayed[table.getn(delayed)].time >= ups[table.getn(ups)].time, delayed)
        C_NewItems.RemoveNewItem(bag, slot)
        check("RemoveNewItem clears it", C_NewItems.IsNewItem(bag, slot) == false)
        c.bag, c.slot = bag, slot
    end,
    mark(),
    function(c) UseContainerItem(c.bag, c.slot) end,
    expect("eq", "PLAYER_EQUIPMENT_CHANGED", function(a) return a[1] == 16 end, 5),
    wait(0.5),
    function(c)
        need("PLAYER_EQUIPMENT_CHANGED(16) came", c.eq ~= nil, { GetInventoryItemLink("player", 16), events_since(c.t, "PLAYER_EQUIPMENT_CHANGED"), events_since(c.t, "UNIT_INVENTORY_CHANGED") })
        check_eq("hasCurrent", c.eq.args[2], true)
        check_eq("one WEAPON_SLOT_CHANGED", table.getn(events_since(c.t, "WEAPON_SLOT_CHANGED")), 1)
        check("UPDATE_INVENTORY_DURABILITY came", table.getn(events_since(c.t, "UPDATE_INVENTORY_DURABILITY")) >= 1)
    end,
    mark(),
    function() PickupInventoryItem(16); PutItemInBackpack() end,
    expect("off", "PLAYER_EQUIPMENT_CHANGED", function(a) return a[1] == 16 end, 5),
    function(c)
        need("unequip came", c.off ~= nil)
        check_eq("hasCurrent false", c.off.args[2], false)
    end,
    gm_at("player", ".additem " .. DAGGER .. " -1"),
})
