-- The ClassicAPI functions the installed addons call: spell effects, bonus healing, spells by
-- aura, tooltip spells and item GUIDs, stack counts, friend notes, chat bubbles, memory use, the
-- level and standing events, turned regions.

listen("FACTION_STANDING_CHANGED", "CHAT_MSG_COMBAT_FACTION_CHANGE", "PLAYER_LEVEL_CHANGED",
    "FRIENDLIST_UPDATE")

local AURA_HEALING = 135
local function healing_of(spell)
    local sum = 0
    for _, e in ipairs(C_Spell.GetSpellEffectInfo(spell) or {}) do
        if e.auraName == AURA_HEALING then sum = sum + e.basePoints + e.baseDice end
    end
    return sum
end

test("C_Spell.GetSpellEffectInfo: the three effects' raw columns", {
    function()
        local t = C_Spell.GetSpellEffectInfo(133)   -- Fireball, rank 1
        check_eq("effects", table.getn(t), 3)
        for i = 1, 3 do
            for _, k in ipairs({ "effect", "auraName", "basePoints", "baseDice", "dieSides",
                "pointsPerLevel", "dicePerLevel", "miscValue" }) do
                check_eq(i .. "." .. k, type(t[i][k]), "number")
            end
        end
        check_eq("school damage", t[1].effect, 2)
        check("its roll", t[1].basePoints > 0 and t[1].dieSides > 0, t[1])
        check_eq("applies an aura", t[2].effect, 6)
        check_eq("periodic damage", t[2].auraName, 3)
        check_eq("no third", t[3].effect, 0)
        info("Fireball:", t[1].basePoints, t[1].baseDice, t[1].dieSides, t[1].pointsPerLevel, t[2].basePoints)
        check_eq("by name", C_Spell.GetSpellEffectInfo("Fireball")[1].effect, 2)
        check_eq("unknown", C_Spell.GetSpellEffectInfo(99999999), nil)
    end,
})

test("C_SpellBook.GetPlayerSpellsByAura", {
    function()
        local dots = C_SpellBook.GetPlayerSpellsByAura(3)
        local last, fireball = 0, false
        for _, id in ipairs(dots) do
            check("ascending", id > last, id)
            last = id
            local has = false
            for _, e in ipairs(C_Spell.GetSpellEffectInfo(id)) do has = has or e.auraName == 3 end
            check("applies it", has, id)
            if GetSpellInfo(id) == "Fireball" then fireball = true end
        end
        check("Fireball among them", fireball, dots)
        check_eq("none", table.getn(C_SpellBook.GetPlayerSpellsByAura(217)), 0)
        check_eq("zero", table.getn(C_SpellBook.GetPlayerSpellsByAura(0)), 0)
        local ok, err = pcall(C_SpellBook.GetPlayerSpellsByAura)
        check("usage", not ok and string.find(err, "Usage: C_SpellBook.GetPlayerSpellsByAura(auraName)", 1, true), err)
    end,
})

local GEM = 19395   -- Rejuvenating Gem, a trinket with healing on it
local BUFF = 23271  -- Ephemeral Power, spell damage and healing
local function find_bag(id)
    for b = 0, 4 do
        for s = 1, GetContainerNumSlots(b) do
            if C_Container.GetContainerItemID(b, s) == id then return b, s end
        end
    end
end

test("GetSpellBonusHealing follows the gear and the buffs", {
    function(c)
        c.before = GetSpellBonusHealing()
        info("bare:", c.before)
        gm(".additem " .. GEM)
    end,
    until_(function() return find_bag(GEM) ~= nil end, 10, "the gem"),
    function(c)
        c.bag, c.slot = find_bag(GEM)
        PickupContainerItem(c.bag, c.slot)
        PickupInventoryItem(13)
    end,
    until_(function() return GetInventoryItemID("player", 13) == GEM end, 10, "worn"),
    wait(0.5),
    function(c)
        local stats = C_Item.GetItemStats and C_Item.GetItemStats("item:" .. GEM) or {}
        c.gem = stats.ITEM_MOD_SPELL_HEALING_DONE_SHORT
        check("the gem has healing", (c.gem or 0) > 0, stats)
        check_eq("with it", GetSpellBonusHealing(), c.before + (c.gem or 0))
    end,
    function(c)
        check("the buff gives healing", healing_of(BUFF) > 0, C_Spell.GetSpellEffectInfo(BUFF))
        gm(".aura " .. BUFF)
    end,
    until_(function() return UnitBuff("player", 1) end, 5, "the buff"),
    wait(0.5),
    function(c)
        check_eq("with the buff", GetSpellBonusHealing(), c.before + c.gem + healing_of(BUFF))
        gm(".unaura " .. BUFF)
        PickupInventoryItem(13)
        PutItemInBackpack()
    end,
    until_(function() return GetInventoryItemID("player", 13) ~= GEM end, 10, "taken off"),
    wait(1),
    function(c) check_eq("bare again", GetSpellBonusHealing(), c.before) end,
})

local CLOTH = 2589
test("C_Item.GetStackCount and the GUID OnTooltipSetItem hands over", {
    function() gm(".additem " .. CLOTH .. " 7") end,
    until_(function() return find_bag(CLOTH) ~= nil end, 10, "the cloth"),
    function(c)
        local b, s = find_bag(CLOTH)
        local _, count = GetContainerItemInfo(b, s)
        local guid = C_Item.GetItemGUID({ bagID = b, slotIndex = s })
        check("a stack", count >= 7, count)
        check_eq("by slot", C_Item.GetStackCount({ bagID = b, slotIndex = s }), count)
        check_eq("by GUID", C_Item.GetStackCount(guid), count)
        check_eq("an empty slot", C_Item.GetStackCount({ equipmentSlotIndex = 2 }), GetInventoryItemLink("player", 2) and 1 or 0)
        check_eq("no such item", C_Item.GetStackCount("0x40000000FFFFFFF0"), 0)
        check_eq("not a location", C_Item.GetStackCount(CLOTH), 0)

        local got, tip = {}, CreateFrame("GameTooltip", "CapiNeedsTip", UIParent, "GameTooltipTemplate")
        tip:SetScript("OnTooltipSetItem", function(self, itemGUID)
            table.insert(got, { self == tip and this == tip, itemGUID, arg1 })
        end)
        tip:SetOwner(UIParent, "ANCHOR_NONE")
        tip:SetBagItem(b, s)
        check_eq("fired once", table.getn(got), 1)
        check_eq("self", got[1] and got[1][1], true)
        check_eq("itemGUID", got[1] and got[1][2], guid)
        check_eq("arg1", got[1] and got[1][3], guid)
        -- The engine's SetHyperlink hides a tooltip that shows the same item, so each has an owner anew.
        tip:SetOwner(UIParent, "ANCHOR_NONE")
        tip:SetHyperlink("item:" .. CLOTH .. ":0:0:0")
        check_eq("a link fires too", table.getn(got), 2)
        check_eq("a link has none", got[2] and got[2][2], nil)
        tip:SetBagItem(b, s)
        check_eq("no spell on an item", tip:GetSpell(), nil)
        local i = 1
        while GetSpellName(i, "spell") ~= "Fireball" do i = i + 1 end
        local name, rank = GetSpellName(i, "spell")
        local fired = table.getn(got)
        tip:SetSpell(i, "spell")
        check_eq("a spell does not fire it", table.getn(got), fired)
        local n, r, id = tip:GetSpell()
        check_eq("spell name", n, name)
        check_eq("spell rank", r, rank)
        check_eq("spell id", C_Spell.GetSpellName(id), name)
        tip:ClearLines()
        check_eq("cleared", tip:GetSpell(), nil)
        tip:Hide()
        PickupContainerItem(b, s)
        DeleteCursorItem()
    end,
})

test("C_FriendList: the friends and their notes", {
    function() gm(".partybot add warrior") end,
    until_(function() return GetNumPartyMembers() > 0 and UnitName("party1") ~= UNKNOWNOBJECT end, 20, "a bot"),
    wait(1),
    function() AddFriend(UnitName("party1")) end,
    until_(function() return GetNumFriends() > 0 and GetFriendInfo(1) ~= nil end, 10, "a friend"),
    function(c)
        c.t = GetTime()
        local name, level, class, area, connected = GetFriendInfo(1)
        local f = C_FriendList.GetFriendInfoByIndex(1)
        check_eq("count", C_FriendList.GetNumFriends(), GetNumFriends())
        check_eq("name", f.name, name)
        check_eq("level", f.level, level)
        check_eq("connected", f.connected, connected and true or false)
        check("guid", string.find(f.guid or "", "^0x%x+$"), f.guid)
        check_eq("afk", f.afk, false)
        check_eq("mobile", f.mobile, false)
        check_eq("past the end", C_FriendList.GetFriendInfoByIndex(GetNumFriends() + 1), nil)
        check_eq("a stranger", C_FriendList.GetFriendInfo("Nobodyhere"), nil)
        C_FriendList.SetFriendNotes(string.upper(name), "good\ttank  ")
        check_eq("the note", C_FriendList.GetFriendInfo(string.lower(name)).notes, "good tank")
        C_FriendList.SetFriendNotesByIndex(1, string.rep("x", 200))
        check_eq("128 at most", string.len(C_FriendList.GetFriendInfoByIndex(1).notes), 128)
        check("FRIENDLIST_UPDATE", table.getn(events_since(c.t, "FRIENDLIST_UPDATE")) >= 2)
        C_FriendList.SetFriendNotes(name, "")
        check_eq("cleared", C_FriendList.GetFriendInfoByIndex(1).notes, nil)
        C_FriendList.SetFriendNotes("Nobodyhere", "x")
        RemoveFriend(1)
    end,
    gm_at("party1", ".partybot remove"),
    until_(function() return GetNumPartyMembers() == 0 end, 10, "alone again"),
})

test("C_ChatBubbles.GetAllChatBubbles", {
    function(c)
        c.cvar = GetCVar("ChatBubbles")
        SetCVar("ChatBubbles", "1")
        SendChatMessage("a bubble of my own", "SAY")
    end,
    until_(function() return table.getn(C_ChatBubbles.GetAllChatBubbles()) > 0 end, 5, "a bubble"),
    function(c)
        local b = C_ChatBubbles.GetAllChatBubbles()[1]
        check_eq("a frame", b:GetObjectType(), "Frame")
        local text
        for _, r in ipairs({ b:GetRegions() }) do
            if r:GetObjectType() == "FontString" then text = r:GetText() end
        end
        check_eq("with the text", text, "a bubble of my own")
        check_eq("the same frame again", C_ChatBubbles.GetAllChatBubbles()[1], b)
        SetCVar("ChatBubbles", c.cvar)
    end,
})

test("FACTION_STANDING_CHANGED follows the reputation line", {
    function(c)
        c.t = GetTime()
        local _, _, _, _, _, value = GetFactionInfoByID and GetFactionInfoByID(72)
        c.value = value
        gm(".modify rep 72 " .. ((value or 0) >= 42000 and 41000 or 42500))
    end,
    wait(1.5),
    function() gm(".modify rep 72 10000") end,
    wait(1.5),
    function(c)
        local got = events_since(c.t, "FACTION_STANDING_CHANGED")
        check("fired", table.getn(got) >= 1, got)
        for _, e in ipairs(got) do
            info("standing:", e.args[1], e.args[2], e.args[3])
            check_eq("Stormwind", e.args[1], 72)
        end
        local last = got[table.getn(got)]
        if last and GetFactionInfoByID then
            local _, _, _, _, _, now = GetFactionInfoByID(72)
            check_eq("the standing after it", last.args[2], now)
        end
    end,
})

test("PLAYER_LEVEL_CHANGED", {
    function(c) c.t = GetTime() c.level = UnitLevel("player") gm(".levelup -1") end,
    until_(function(c) return UnitLevel("player") == c.level - 1 end, 10, "a level down"),
    wait(0.5),
    function(c)
        local e = events_since(c.t, "PLAYER_LEVEL_CHANGED")
        check_eq("once", table.getn(e), 1)
        check_eq("old", e[1] and e[1].args[1], c.level)
        check_eq("new", e[1] and e[1].args[2], c.level - 1)
        check_eq("real", e[1] and e[1].args[3], true)
        gm(".levelup 1")
    end,
    until_(function(c) return UnitLevel("player") == c.level end, 10, "back up"),
    wait(0.5),
    function(c) check_eq("twice", table.getn(events_since(c.t, "PLAYER_LEVEL_CHANGED")), 2) end,
})

test("SetRotation, GetRotation and IsMouseOver on textures and strings", {
    function()
        local f = CreateFrame("Frame", nil, UIParent)
        f:SetWidth(100) f:SetHeight(20) f:SetPoint("CENTER", UIParent, "CENTER", 0, 0)
        local t = f:CreateTexture() t:SetAllPoints(f)
        local s = f:CreateFontString(nil, "ARTWORK", "GameFontNormal") s:SetPoint("CENTER", f) s:SetText("turned")
        s:GetWidth()    -- measured
        for name, r in pairs({ texture = t, fontstring = s }) do
            check_eq(name .. " at rest", r:GetRotation(), 0)
            local l, w = r:GetLeft(), r:GetWidth()
            r:SetRotation(math.pi / 2)
            check("turned " .. name, math.abs(r:GetRotation() - math.pi / 2) < 1e-6, r:GetRotation())
            r:SetRotation(1, 0, 0)
            check_eq("the rect stays " .. name, r:GetLeft(), l)
            check_eq("the width stays " .. name, r:GetWidth(), w)
            r:SetRotation(0)
            check_eq("back " .. name, r:GetRotation(), 0)
            local ok, err = pcall(r.SetRotation, r)
            check("usage " .. name, not ok and string.find(err, "Usage: " .. name .. ":SetRotation(angle [, cx, cy])", 1, true), err)
            check_eq("over " .. name, type(r:IsMouseOver()), "boolean")
            check_eq("the whole screen " .. name, r:IsMouseOver(5000, -5000, -5000, 5000), true)
            check_eq("none of it " .. name, r:IsMouseOver(-5000, 5000, 5000, -5000), false)
        end
        f:Hide()
    end,
})

test("PlayerModel:SetDisplayInfo takes a display", {
    function()
        local m = CreateFrame("PlayerModel", nil, UIParent)
        m:SetWidth(100) m:SetHeight(100) m:SetPoint("CENTER", UIParent)
        m:SetDisplayInfo(0)
        m:SetDisplayInfo(15990)
        m:SetFacing(-.5)
        local ok, err = pcall(m.SetDisplayInfo, m)
        check("usage", not ok and string.find(err, "Usage: SetDisplayInfo(displayID)", 1, true), err)
        m:Hide()
    end,
})

test("GetAddOnMemoryUsage", {
    function()
        UpdateAddOnMemoryUsage()
        check_eq("a stranger", GetAddOnMemoryUsage("NoSuchAddOnHere"), 0)
        local ok, err = pcall(GetAddOnMemoryUsage)
        check("usage", not ok and string.find(err, 'Usage: GetAddOnMemoryUsage(index or "name")', 1, true), err)
        for i = 1, GetNumAddOns() do check_eq("a number", type(GetAddOnMemoryUsage(i)), "number") end
    end,
})
