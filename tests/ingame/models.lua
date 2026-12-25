-- The later methods of PlayerModel, DressUpModel and GameTooltip.
local function pane(kind, name, x)
    local p = getglobal(name) or CreateFrame(kind, name, UIParent)
    p:SetWidth(130) p:SetHeight(170) p:ClearAllPoints() p:SetPoint("CENTER", UIParent, "CENTER", x, 40)
    p:SetFrameStrata("DIALOG")
    p:Show()
    return p
end

test("a model pane's subject, animation and camera", {
    function()
        local p = pane("PlayerModel", "CapiPane1", -210)
        check_eq("no unit", p:CanSetUnit("party4"), false)
        check_eq("player", p:CanSetUnit("player"), true)
        check_eq("nothing shown", p:GetDisplayInfo(), 0)
        check_eq("SetUnit", p:SetUnit("player"), true)
        check("its display", p:GetDisplayInfo() > 0)
        check("a usage error", not pcall(p.SetCamDistanceScale, p, 0))
        local z = pane("PlayerModel", "CapiPane2", -70)
        z:SetUnit("player") z:SetPortraitZoom(1)
        local far = pane("PlayerModel", "CapiPane3", 70)
        far:SetUnit("player") far:SetCamDistanceScale(2)
        far:SetDoBlend(true) check_eq("blend", far:GetDoBlend(), true)
        far:FreezeAnimation(69, 0, 500)
        local item = pane("PlayerModel", "CapiPane4", 210)
        item:SetItem(19019)
        return 3
    end,
    function()
        check("dances", CapiPane1:HasAnimation(69)) check("no such animation", not CapiPane1:HasAnimation(9999))
        CapiPane1:SetAnimation(69)
        CapiPane1:ApplySpellVisualKit(989)
        return 1
    end,
    function() Screenshot() return 0.5 end,
    function()
        CapiPane1:SetKeepModelOnHide(true) CapiPane1:Hide() CapiPane1:Show()
        check_eq("keeps", CapiPane1:GetKeepModelOnHide(), true)
        CapiPane4:SetCreature(1)
        CapiPane2:SetDisplayInfo(49)
        check_eq("display", CapiPane2:GetDisplayInfo(), 49)
        return 1.5
    end,
    function() Screenshot() return 0.5 end,
    function() for i = 1, 4 do getglobal("CapiPane" .. i):Hide() end end,
})

test("the dressing room's later methods", {
    function()
        local d = pane("DressUpModel", "CapiDress", 0)
        d:SetUnit("player")
        __classicapi_item_record(19019, true) __classicapi_item_record(6948, true)
        return 2.5
    end,
    function()
        local d, R = CapiDress, Enum.ItemTryOnReason
        check("ready", d:IsGeoReady())
        check("head", d:IsSlotAllowed(1)) check("hand", d:IsSlotVisible(16)) check("no finger", not d:IsSlotAllowed(11))
        check_eq("a sword", d:TryOn(19019), R.Success)
        check_eq("a hearthstone", d:SetItemTransmogInfo({ appearanceID = 6948 }), R.NotEquippable)
        check_eq("as transmog", d:SetItemTransmogInfo({ appearanceID = 19019 }, 16), R.Success)
        check_eq("worn", d:GetItemTransmogInfo(16).appearanceID, 19019)
        check_eq("drawn", d:GetSheathed(), false)
        d:SetSheathed(true) check_eq("sheathed", d:GetSheathed(), true)
        return 1
    end,
    function() Screenshot() return 0.5 end,
    function()
        CapiDress:SetSheathed(false)
        CapiDress:SetAutoDress(false) check_eq("auto dress", CapiDress:GetAutoDress(), false)
        CapiDress:SetUnit("player")
        check_eq("nothing on", CapiDress:GetItemTransmogInfo(16).appearanceID, 0)
        CapiDress:SetAutoDress(true) CapiDress:Hide()
    end,
})

test("a tooltip's textures, items and objects", {
    function()
        GameTooltip:SetOwner(UIParent, "ANCHOR_NONE")
        GameTooltip:SetPoint("CENTER", UIParent, "CENTER", 0, 0)
        GameTooltip:AddLine("Head")
        check_eq("not on the first line", GameTooltip:AddTexture("Interface\\Icons\\INV_Misc_Bag_08"), false)
        GameTooltip:AddLine("A line") GameTooltip:Show()
        check_eq("placed", GameTooltip:AddTexture("Interface\\Icons\\INV_Misc_Bag_08"), true)
        check_eq("once", GameTooltip:AddTexture("Interface\\Icons\\INV_Misc_Bag_08"), false)
        GameTooltip:AddLine("The next") GameTooltip:Show()
        check("moved in", GameTooltipTextLeft2:GetLeft() > GameTooltipTextLeft1:GetLeft() + 5)
        check("the next is not", math.abs(GameTooltipTextLeft3:GetLeft() - GameTooltipTextLeft1:GetLeft()) < 0.5)
        check_eq("no object", GameTooltip:HasGameObject(), false) check_eq("nor its name", GameTooltip:GetGameObject(), nil)
        return 0.5
    end,
    function() Screenshot() return 0.5 end,
    function()
        GameTooltip:ClearLines() GameTooltip:Hide()
        check("gone with the lines", not GameTooltipTexture1:IsShown())
        GameTooltip:SetItemByGUID("0x4000000000000001") check("no such item", not GameTooltip:IsShown())
        local guid
        for slot = 1, 16 do
            local loc = ItemLocation:CreateFromBagAndSlot(0, slot)
            if GetContainerItemLink(0, slot) then guid = C_Item.GetItemGUID(loc) break end
        end
        if guid then
            GameTooltip:SetOwner(UIParent, "ANCHOR_NONE")
            GameTooltip:SetItemByGUID(guid) check("an item", GameTooltip:NumLines() > 0)
        end
        GameTooltip:Hide()
    end,
})
