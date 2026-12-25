-- Action slots 121 to 360, equipment sets as action buttons and the cursor's contents.

-- A spell of the book that a bar takes.
local function castable()
    for i = 1, 200 do
        if not GetSpellName(i, "spell") then return nil end
        if not IsPassiveSpell(i, "spell") then return i end
    end
end

local function clear(slot)
    if HasAction(slot) then PickupAction(slot) end
    ClearCursor()
end

test("a slot past 120 takes, shows and uses an action", { function(c)
    ClearCursor()
    clear(200) clear(201)
    c.t = GetTime()
    listen("ACTIONBAR_SLOT_CHANGED") listen("CURSOR_CHANGED")
    c.at = castable()
    need("a castable spell", c.at)
    PickupSpell(c.at, "spell")
    local kind, slot, book, id = GetCursorInfo()
    check_eq("a spell on the cursor", kind, "spell")
    check_eq("its slot", slot, c.at)
    check_eq("its book", book, "spell")
    c.id = id
    return 0.3
end, function(c)
    local e = events_since(c.t, "CURSOR_CHANGED")
    check("CURSOR_CHANGED", e[1] and e[1].args[2] == Enum.UICursorType.Spell and e[1].args[3] == 0, e[1])
    PlaceAction(200)
    check_eq("placed", C_ActionBar.HasAction(200), true)
    check("signalled", table.getn(events_since(c.t, "ACTIONBAR_SLOT_CHANGED", function(a) return a[1] == 200 end)) == 1)
    local kind, id = GetActionInfo(200)
    check_eq("holds a spell", kind, "spell")
    check_eq("that one", id, c.id)
    check("has its icon", GetActionTexture(200) == GetSpellTexture(c.at, "spell"), GetActionTexture(200))
    check_eq("nothing on the cursor", GetCursorInfo(), nil)
    PickupAction(200)
    PlaceAction(201)
    check_eq("moved on", HasAction(200), nil)
    check_eq("to 201", HasAction(201), 1)
    check_eq("C_ActionBar outside the slots", C_ActionBar.HasAction(361), nil)
    clear(201)
    check_eq("cleared", HasAction(201), nil)
end })

test("an equipment set as an action button", { function(c)
    ClearCursor()
    clear(100) clear(300)
    local old = C_EquipmentSet.GetEquipmentSetID("Bars")
    if old then C_EquipmentSet.DeleteEquipmentSet(old) end
    c.set = C_EquipmentSet.CreateEquipmentSet("Bars", "Interface\\Icons\\INV_Sword_04")
    need("a set", c.set)
    c.t = GetTime()
    listen("WEAR_EQUIPMENT_SET") listen("ACTIONBAR_SLOT_CHANGED")
    C_EquipmentSet.PickupEquipmentSet(c.set)
    local kind, name = GetCursorInfo()
    check_eq("a set on the cursor", kind, "equipmentset")
    check_eq("by name", name, "Bars")
    PlaceAction(100)
    C_EquipmentSet.PickupEquipmentSet(c.set)
    PlaceAction(300)
    for _, slot in ipairs({ 100, 300 }) do
        local kind, name = GetActionInfo(slot)
        check_eq("slot " .. slot, kind, "equipmentset")
        check_eq("text " .. slot, GetActionText(slot), "Bars")
        check_eq("icon " .. slot, GetActionTexture(slot), "Interface\\Icons\\INV_Sword_04")
        check_eq("usable " .. slot, IsUsableAction(slot), 1)
    end
    UseAction(100)
    return 0.5
end, function(c)
    check("the press asks for the set", table.getn(events_since(c.t, "WEAR_EQUIPMENT_SET", function(a) return a[1] == c.set end)) == 1)
    C_EquipmentSet.ModifyEquipmentSet(c.set, "Bars2")
    check_eq("renamed", GetActionText(300), "Bars2")
    C_EquipmentSet.DeleteEquipmentSet(c.set)
    check_eq("gone with the set", HasAction(100), nil)
    check_eq("past 120 too", HasAction(300), nil)
end })

test("the cursor's money and items", { function() gm(".modify money 100") return 0.5 end, function(c)
    return 1
end, function(c)
    ClearCursor()
    check_eq("empty", GetCursorInfo(), nil)
    PickupPlayerMoney(5)
    local kind, copper = GetCursorInfo()
    check_eq("money", kind, "money")
    check_eq("copper", copper, 5)
    ClearCursor()
    for slot = 1, 16 do
        local link = GetContainerItemLink(0, slot)
        if link then
            PickupContainerItem(0, slot)
            local kind, id, held = GetCursorInfo()
            check_eq("item", kind, "item")
            check_eq("its link", held, link)
            ClearCursor()
            break
        end
    end
    check_eq("no macro", CursorHasMacro(), false)
end })
