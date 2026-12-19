-- A real fight through ClassicAPI's combat log and aura readers (app/combatlog.rs, app/auras.rs):
-- a Frostbolt's SPELL_DAMAGE and its slow's SPELL_AURA_APPLIED / REMOVED on the mob, and the
-- slow read back off the mob with C_UnitAuras (source, duration). The runner's recorder keeps
-- nine arguments, so the log's are kept here whole.

local FB1 = 116
CLOG = {}
local clog = CreateFrame("Frame")
clog:RegisterEvent("COMBAT_LOG_EVENT_UNFILTERED")
clog:SetScript("OnEvent", function()
    table.insert(CLOG, { time = GetTime(), sub = arg2, src = arg4, dst = arg8, spell = arg12,
        name = arg13, a15 = arg15, a16 = arg16 })
end)
local function clog_since(t, sub, f)
    for _, e in ipairs(CLOG) do
        if e.time >= t and e.sub == sub and (not f or f(e)) then return e end
    end
end

test("a Frostbolt at a mob: SPELL_DAMAGE, its slow applied and read back, then removed", {
    refresh(), target_mob(), hold_mob(true), mark(),
    function() CastSpellByName("Frostbolt(Rank 1)") end,
    until_(function(c)
        c.dmg = clog_since(c.t, "SPELL_DAMAGE", function(e) return e.spell == FB1 and e.dst == c.mob end)
        return c.dmg ~= nil
    end, 4, "SPELL_DAMAGE for the Frostbolt"),
    until_(function(c)
        c.app = clog_since(c.t, "SPELL_AURA_APPLIED", function(e) return e.spell == FB1 and e.dst == c.mob end)
        return c.app ~= nil
    end, 2, "SPELL_AURA_APPLIED for its slow"),
    function(c)
        need("the damage line", c.dmg ~= nil)
        check_eq("from me", c.dmg.src, UnitGUID("player"))
        check_eq("its spell name", c.dmg.name, "Frostbolt")
        check("an amount", type(c.dmg.a15) == "number" and c.dmg.a15 > 0, c.dmg.a15)
        check_eq("the slow is a DEBUFF", c.app and c.app.a15, "DEBUFF")
        -- The mob still targeted: its debuff as C_UnitAuras reads it.
        local d = C_UnitAuras.GetAuraDataBySpellName("target", "Frostbolt", "HARMFUL")
        need("the slow on the mob", d ~= nil)
        check_eq("isHarmful", d.isHarmful, true)
        check_eq("my aura", d.sourceUnit, "player")
        check_eq("its duration, as the spell's", d.duration, GetSpellDuration(FB1) / 1000)
        check("its expiration ahead", d.expirationTime > GetTime() and d.expirationTime <= GetTime() + d.duration + 0.5,
            d.expirationTime - GetTime())
        c.left = d.expirationTime - GetTime()
    end,
    until_(function(c)
        c.rem = clog_since(c.t, "SPELL_AURA_REMOVED", function(e) return e.spell == FB1 and e.dst == c.mob end)
        return c.rem ~= nil
    end, 14, "SPELL_AURA_REMOVED when the slow runs out"),
    function(c)
        check_eq("gone from the mob", C_UnitAuras.GetAuraDataBySpellName("target", "Frostbolt", "HARMFUL"), nil)
    end,
})
