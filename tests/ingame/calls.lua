-- The functions ClassicAPI's own windows call, the record loads and the profession links.

local HEARTHSTONE = 6948

test("Item loads: an item never seen answers with both events", { function(c)
    -- Items the client has no reason to hold: the first one it does not know is asked for.
    c.id = nil
    for _, id in ipairs({ 18609, 18608, 17063, 18814, 19138, 18817, 17182, 18803 }) do
        if not C_Item.IsItemDataCachedByID(id) then c.id = id break end
    end
    -- The test home keeps its item cache between runs, so past those: the first raid sets.
    for id = 16795, 16868 do
        if c.id then break end
        if not C_Item.IsItemDataCachedByID(id) then c.id = id end
    end
    need("an item not in the cache", c.id)
    info("asking for", c.id)
    c.t = GetTime()
    listen("ITEM_DATA_LOAD_RESULT") listen("GET_ITEM_INFO_RECEIVED")
    check_eq("GetItemInfo misses", GetItemInfo(c.id), nil)
    C_Item.RequestLoadItemDataByID(c.id)
    C_Item.RequestLoadItemDataByID(c.id)
end,
expect("load", "ITEM_DATA_LOAD_RESULT", nil, 8),
expect("info", "GET_ITEM_INFO_RECEIVED", nil, 8),
function(c)
    check("the request is answered", c.load and c.load.args[1] == c.id and c.load.args[2], c.load and c.load.args)
    check("the reader is answered", c.info and c.info.args[1] == c.id and c.info.args[2], c.info and c.info.args)
    check_eq("once per request", table.getn(events_since(c.t, "ITEM_DATA_LOAD_RESULT")), 2)
    check("GetItemInfo answers inside the event", GetItemInfo(c.id) ~= nil)
    local t = GetTime()
    C_Item.RequestLoadItemDataByID(c.id)
    check_eq("a held item answers in the call", table.getn(events_since(t, "ITEM_DATA_LOAD_RESULT",
        function(a) return a[1] == c.id end)) >= 1, true)
end,
function(c) c.t = GetTime() C_Item.RequestLoadItemDataByID(9999999) end,
expect("bad", "ITEM_DATA_LOAD_RESULT", function(a) return a[1] == 9999999 end, 20),
function(c) check("an unknown item fails", c.bad and not c.bad.args[2], c.bad and c.bad.args) end })

test("Creature and object loads", { function(c)
    c.t = GetTime()
    listen("CREATURE_DATA_LOAD_RESULT") listen("GAMEOBJECT_DATA_LOAD_RESULT")
    check_eq("a creature", C_CreatureInfo.RequestLoadCreatureByID(448), true)
    check_eq("an object", C_GameObjectInfo.RequestLoadGameObjectByID(1731), true)
    check_eq("no such creature ID", C_CreatureInfo.RequestLoadCreatureByID(0), false)
end,
expect("creature", "CREATURE_DATA_LOAD_RESULT", function(a) return a[1] == 448 end, 8),
expect("object", "GAMEOBJECT_DATA_LOAD_RESULT", function(a) return a[1] == 1731 end, 8),
function(c)
    check("the creature came", c.creature and c.creature.args[2], c.creature and c.creature.args)
    check("the object came", c.object and c.object.args[2], c.object and c.object.args)
end })

test("Spell text, mounts and the player's body", { function(c)
    local text = C_Spell.GetSpellDescription(133)
    info("Fireball", text)
    check("a description", type(text) == "string" and string.find(text, "Fire damage"), text)
    check_eq("no such spell", C_Spell.GetSpellDescription(9999999), nil)
    check_eq("DoesSpellExist", C_Spell.DoesSpellExist(133), true)
    c.t = GetTime()
    listen("SPELL_DATA_LOAD_RESULT")
    C_Spell.RequestLoadSpellData(133)
    local e = events_since(c.t, "SPELL_DATA_LOAD_RESULT")[1]
    check("a spell load answers in the call", e and e.args[1] == 133 and e.args[2], e and e.args)
    check_eq("a mount spell", C_MountJournal.GetMountFromSpell(458), 458)
    check_eq("not a mount", C_MountJournal.GetMountFromSpell(133), nil)
    C_MountJournal.GetMountInfoExtraByID(458)
    local display, native = C_PlayerInfo.GetDisplayID(), C_PlayerInfo.GetNativeDisplayID()
    info("display", display, native, GetSheathState())
    check("my display", display > 0 and display == native)
    check_eq("my race's own", C_PlayerInfo.IsDisplayRaceNative(), true)
end,
until_(function() return (C_MountJournal.GetMountInfoExtraByID(458)) ~= nil end, 8),
function()
    local display, _, _, _, kind = C_MountJournal.GetMountInfoExtraByID(458)
    check("the mount's display", display and display > 0, display)
    check_eq("its type", kind, 230)
end })

test("Event callbacks, CancelSpellByName, targeting players", { function(c)
    local got
    local cb = C_FunctionContainers.CreateCallback(function(owner, unit) got = unit end)
    RegisterEventCallback("MINIMAP_PING", cb)
    __classicapi_fire("MINIMAP_PING", "player", 0, 0)
    check_eq("a callback", got, "player")
    UnregisterEventCallback("MINIMAP_PING", cb)
    ClearTarget()
    TargetNearestEnemyPlayer()
    TargetNearestFriendPlayer()
    CastSpellByName("Arcane Intellect", 1)
end,
until_(function() return C_UnitAuras.GetAuraDataBySpellName("player", "Arcane Intellect") end, 6),
function()
    check("buffed", C_UnitAuras.GetAuraDataBySpellName("player", "Arcane Intellect"))
    check("no player is near", not UnitExists("target") or UnitIsPlayer("target"))
    CancelSpellByName("arcane intellect(Rank 1)")
end,
until_(function() return not C_UnitAuras.GetAuraDataBySpellName("player", "Arcane Intellect") end, 6),
function() check("cancelled by name", not C_UnitAuras.GetAuraDataBySpellName("player", "Arcane Intellect")) end })

test("Modified clicks and the links' globals", { function()
    for _, f in ipairs({ "GetTradeSkillListLink", "GetCraftListLink", "IsTradeSkillLinked", "IsCraftLinked",
        "SetModifiedClick", "GetModifiedClick", "IsModifiedClick" }) do
        check_eq(f, type(getglobal(f)), "function")
    end
    check("no book open is not linked", not IsTradeSkillLinked() and not IsCraftLinked())
    info("CHATLINK", GetModifiedClick("CHATLINK"))
end })
