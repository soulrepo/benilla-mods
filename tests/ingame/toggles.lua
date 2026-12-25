-- The options that change what the client does with a click, a greater demon and the spell queue:
-- NP_PreventRightClickTargetChange, NP_PreventRightClickPvPAttack, NP_PreserveGreaterDemonAutocast,
-- NP_ReplaceMatchingNonGcdCategory, NP_OptimizeBufferUsingPacketTimings.

-- The nameplate buttons shown, by the name on them.
local function plate(name)
    local kids = { WorldFrame:GetChildren() }
    for _, f in ipairs(kids) do
        if f:IsVisible() and f:GetObjectType() == "Button" and not f:GetName() then
            local regions = { f:GetRegions() }
            for _, r in ipairs(regions) do
                if r.GetText and r:GetText() == name then return f end
            end
        end
    end
end

test("NP_PreventRightClickTargetChange: in combat a right-click keeps the target", {
    function() ShowNameplates() SetCVar("NP_PreventRightClickTargetChange", "0") end,
    target_mob(),
    until_(function(c) c.plate = plate(MOB.name) return c.plate end, 4, "the wolf has a nameplate"),
    function(c) need("a plate", c.plate) TargetUnit("player") return 0.4 end,
    -- Off, and out of combat: the click selects.
    function(c) SetCVar("NP_PreventRightClickTargetChange", "1") return 0.2 end,
    function(c) c.fighting = UnitAffectingCombat("player") plate(MOB.name):Click("RightButton") return 0.4 end,
    function(c)
        check("out of combat", not c.fighting)
        check_eq("out of combat it still selects", UnitName("target"), MOB.name)
        AttackTarget()
    end,
    gm_at("player", ".combatstop"),
    function(c) TargetUnit(c.mob) return 0.3 end,
    hold_mob(true),
    refresh(),
    function(c) TargetUnit(c.mob) return 0.3 end,
    function() CastSpellByName("Fire Blast(Rank 1)") end,
    until_(function() return UnitAffectingCombat("player") end, 5, "in combat"),
    function() TargetUnit("player") return 0.4 end,
    function() plate(MOB.name):Click("RightButton") return 0.4 end,
    function()
        check("in combat still", UnitAffectingCombat("player"))
        check("the target stays", UnitIsUnit("target", "player"), UnitName("target"))
        plate(MOB.name):Click("LeftButton")
        return 0.4
    end,
    function()
        check_eq("a left-click selects", UnitName("target"), MOB.name)
        TargetUnit("player")
        SetCVar("NP_PreventRightClickTargetChange", "0")
        return 0.4
    end,
    function() plate(MOB.name):Click("RightButton") return 0.4 end,
    function() check_eq("off, it selects", UnitName("target"), MOB.name) end,
})

test("NP_PreventRightClickPvPAttack: a right-click on a flagged player does nothing", {
    function() gm(".partybot add warrior") end,
    until_(function() return UnitExists("party1") and UnitName("party1") ~= "Unknown" end, 20, "the bot joins"),
    wait(4),
    gm_at("party1", ".pvp on"),
    function(c)
        c.name = UnitName("party1")
        ShowFriendNameplates()
        SetCVar("NP_PreventRightClickPvPAttack", "1")
        TargetUnit("player")
        return 1
    end,
    function(c) info("bot", c.name, "pvp", UnitIsPVP("party1"), "plate", plate(c.name) ~= nil) end,
    until_(function(c) return plate(c.name) end, 5, "the bot has a nameplate"),
    function(c)
        need("the bot is flagged and has a plate", UnitIsPVP("party1") and plate(c.name))
        plate(c.name):Click("RightButton")
        return 0.4
    end,
    function(c)
        check("the target stays", UnitIsUnit("target", "player"), UnitName("target"))
        SetCVar("NP_PreventRightClickPvPAttack", "0")
        return 0.2
    end,
    function(c) plate(c.name):Click("RightButton") return 0.4 end,
    function(c) check_eq("off, it selects", UnitName("target"), c.name) HideFriendNameplates() end,
    gm_at("party1", ".partybot remove"),
    wait(1),
})

-- A wolf in a Doomguard's body, possessed: the pet's guid is set with display 1912.
test("NP_PreserveGreaterDemonAutocast: a Doomguard's reaction is kept and given back", {
    function() check_eq("the CVars start empty", GetCVar("NP_InfernalAutocastData"), "") end,
    function() SetCVar("NP_DoomguardAutocastData", "") end,
    target_mob(),
    function() gm(".modify morph 1912") return 1 end,
    function() gm(".possess") end,
    until_(function() return UnitExists("pet") end, 5, "the wolf is my pet"),
    wait(0.5),
    function() need("a pet", UnitExists("pet")) PetPassiveMode() return 0.4 end,
    function() check_eq("passive kept", GetCVar("NP_DoomguardAutocastData"), "9:100663296") PetAggressiveMode() return 0.4 end,
    function() check_eq("aggressive takes its place", GetCVar("NP_DoomguardAutocastData"), "7:100663298") end,
    gm_at("pet", ".die"),
    -- The dead wolf goes first: the next possession is told by a pet that is there again.
    until_(function() return not UnitExists("pet") end, 15, "the first pet is gone"),
    wait(1),
    function() ClearTarget() SetCVar("NP_DoomguardAutocastData", "3:3238002695,9:100663296") end,
    target_mob(),
    function() gm(".modify morph 1912") return 1 end,
    mark(),
    function() listen("PET_BAR_UPDATE") gm(".possess") end,
    until_(function() return UnitExists("pet") end, 5, "the next one is my pet"),
    wait(0.5),
    function()
        local name, _, _, _, _, allowed, on = GetPetActionInfo(4)
        check("slot 4 has the kept spell, autocast on", name and allowed and on, { name, allowed, on })
        local passive
        for i = 1, 10 do
            local n, _, _, _, active = GetPetActionInfo(i)
            if n == "PET_MODE_PASSIVE" then passive = active end
        end
        check("passive is lit", passive, passive)
    end,
    gm_at("pet", ".die"),
    wait(1),
    function() SetCVar("NP_DoomguardAutocastData", "") end,
})

local QUEUED = 1
test("NP_ReplaceMatchingNonGcdCategory: which spells it can be tried on", {
    function()
        for tab = 1, GetNumSpellTabs() do
            local _, _, off, n = GetSpellTabInfo(tab)
            for i = off + 1, off + n do
                local name, rank, id = GetSpellName(i, "spell")
                if id and GetSpellRecField(id, "startRecoveryTime") == 0 and GetSpellRecField(id, "startRecoveryCategory") ~= 0 then
                    info("off the GCD with a category", name, rank, id, GetSpellRecField(id, "startRecoveryCategory"))
                end
            end
        end
    end,
})

test("NP_OptimizeBufferUsingPacketTimings: queued casts still go out one after another", {
    function() SetCVar("NP_OptimizeBufferUsingPacketTimings", "1") listen("SPELL_START_SELF", "SPELL_FAILED_SELF") end,
    refresh(), target_mob(), mark(),
    function(c) c.i = 0 CastSpellByName("Frostbolt(Rank 1)") end,
    until_(function(c)
        CastSpellByName("Frostbolt(Rank 1)")
        return table.getn(events_since(c.t, "SPELL_START_SELF")) >= 5
    end, 12, "five Frostbolts start"),
    function(c)
        local e = events_since(c.t, "SPELL_START_SELF")
        for i = 2, table.getn(e) do info("gap", string.format("%.3f", e[i].time - e[i - 1].time)) end
        local f = events_since(c.t, "SPELL_FAILED_SELF")
        check("none refused", table.getn(f) == 0, f[1] and f[1].args)
        SetCVar("NP_OptimizeBufferUsingPacketTimings", "0")
        return 2
    end,
})
