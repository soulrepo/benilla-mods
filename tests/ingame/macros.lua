-- Macros: `#` lines never run (macro/RunBody.cpp), and an action-bar macro shows the spell of its
-- `#showtooltip` line (macro/ShowTooltip.cpp, IconPath.cpp, tooltip/SetAction.cpp, Display.cpp).

local NAME = "OctoTipTest"
listen("CHAT_MSG_SAY")

local function cleanup(c)
    if c.slot and HasAction(c.slot) then PickupAction(c.slot) ClearCursor() end
    local i = GetMacroIndexByName(NAME)
    if i and i > 0 then DeleteMacro(i) end
end

test("a #showtooltip macro on a bar shows its spell and sends no # line", {
    function(c)
        cleanup(c)
        for slot = 1, 120 do
            if not HasAction(slot) then c.slot = slot break end
        end
        need("a free action slot", c.slot)
        OCTO_MACRO_RAN = nil
        c.index = CreateMacro(NAME, "Interface\\Icons\\INV_Misc_QuestionMark", "#showtooltip Frostbolt\n  #show\n/script OCTO_MACRO_RAN = 1", 1)
        if type(c.index) ~= "number" then c.index = GetMacroIndexByName(NAME) end
        need("the macro was made", c.index and c.index > 0, c.index)
        PickupMacro(c.index)
        PlaceAction(c.slot)
        ClearCursor()
    end,
    wait(0.5),
    function(c)
        check_eq("the slot holds the macro", GetActionText(c.slot), NAME)
        local tex = GetActionTexture(c.slot) or ""
        check("the icon is Frostbolt's", string.find(string.lower(tex), "frostbolt", 1, true) ~= nil, tex)
        local start, dur, on = GetActionCooldown(c.slot)
        check("a cooldown answer", type(start) == "number" and type(dur) == "number", { start, dur, on })
        GameTooltip:SetOwner(UIParent, "ANCHOR_NONE")
        GameTooltip:SetAction(c.slot)
        check_eq("the tooltip is Frostbolt's", GameTooltipTextLeft1:GetText(), "Frostbolt")
        GameTooltip:Hide()
    end,
    mark(),
    function(c) UseAction(c.slot) end,
    wait(1),
    function(c)
        check_eq("the /script line ran", OCTO_MACRO_RAN, 1)
        local said = events_since(c.t, "CHAT_MSG_SAY", function(a) return string.find(a[1] or "", "#show", 1, true) end)
        check("no # line was said", table.getn(said) == 0, said)
    end,
    function(c)
        check_eq("SetMacroDisplay names a spell", C_Macro.SetMacroDisplay(c.index, "Fireball"), true)
        local tex = GetActionTexture(c.slot) or ""
        check("the published spell's icon", string.find(string.lower(tex), "flamebolt", 1, true) ~= nil, tex)
        C_Macro.SetMacroDisplay(c.index, nil)
        tex = GetActionTexture(c.slot) or ""
        check("released, the body's spell again", string.find(string.lower(tex), "frostbolt", 1, true) ~= nil, tex)
        cleanup(c)
    end,
})
