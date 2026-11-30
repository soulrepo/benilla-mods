-- Mixins behind ui/templates.xml.

PanelResizeButtonMixin = {}

function PanelResizeButtonMixin:Init(target, minW, minH, maxW, maxH)
    self.target = target
    if target and target.SetResizeBounds then target:SetResizeBounds(minW, minH, maxW, maxH) end
end

function PanelResizeButtonMixin:OnMouseDown(button)
    local t = self.target or self:GetParent()
    if t and t.StartSizing and (button == nil or button == "LeftButton") then
        t:StartSizing("BOTTOMRIGHT")
    end
end

function PanelResizeButtonMixin:OnMouseUp()
    local t = self.target or self:GetParent()
    if t and t.StopMovingOrSizing then t:StopMovingOrSizing() end
end
