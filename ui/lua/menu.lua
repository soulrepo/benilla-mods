-- The later clients' menus (ClassicAPI ships them; pfUI's dropdowns and context menus use them):
-- element descriptions built by a generator, a dropdown button that opens them, context menus at
-- the cursor, and one open menu at a time. Rendered with plain 1.12 frames.

MenuResponse = MenuResponse or { Open = 1, Refresh = 2, Close = 3, CloseAll = 4 }

MenuStyleMixin = MenuStyleMixin or {}
function MenuStyleMixin:Generate() end
function MenuStyleMixin:GetInset() return { left = 4, top = 4, right = 4, bottom = 4 } end
function MenuStyleMixin:GetChildExtentPadding() return { width = 0, height = 0 } end

-- ── Element descriptions ─────────────────────────────────────────────────────────────────────

ElementDescriptionMixin = {}

local function newDescription(kind, text)
    local d = CreateFromMixins(ElementDescriptionMixin)
    d.kind, d.text, d.children, d.initializers, d.enabled = kind, text, {}, {}, true
    return d
end

function ElementDescriptionMixin:Add(child) table.insert(self.children, child); return child end
function ElementDescriptionMixin:AddInitializer(f) table.insert(self.initializers, f) end
function ElementDescriptionMixin:SetTag(tag, data) self.tag, self.tagData = tag, data end
function ElementDescriptionMixin:GetTag() return self.tag, self.tagData end
function ElementDescriptionMixin:SetEnabled(e) self.enabled = e end
function ElementDescriptionMixin:IsEnabled()
    if type(self.enabled) == "function" then return self.enabled(self) end
    return self.enabled ~= false
end
function ElementDescriptionMixin:SetResponse(r) self.response = r end
function ElementDescriptionMixin:SetTooltip(f) self.tooltip = f end
function ElementDescriptionMixin:SetData(d) self.data = d end
function ElementDescriptionMixin:GetData() return self.data end
function ElementDescriptionMixin:SetIsSelected(f) self.isSelected = f end
function ElementDescriptionMixin:SetSelectionIgnored() self.selectionIgnored = true end
function ElementDescriptionMixin:SetScrollMode(h) self.scrollHeight = h end
function ElementDescriptionMixin:SetGridMode() end
function ElementDescriptionMixin:SetMinimumWidth(w) self.minWidth = w end
function ElementDescriptionMixin:HasElements() return table.getn(self.children) > 0 end
function ElementDescriptionMixin:EnumerateElementDescriptions() return ipairs(self.children) end
function ElementDescriptionMixin:IsSelected()
    if self.isSelected then return self.isSelected(self.data) and true or false end
    return false
end

function ElementDescriptionMixin:CreateButton(text, callback, data)
    local d = self:Add(newDescription("button", text))
    d.callback, d.data = callback, data
    return d
end
function ElementDescriptionMixin:CreateRadio(text, isSelected, setSelected, data)
    local d = self:Add(newDescription("radio", text))
    d.isSelected, d.callback, d.data = isSelected, setSelected, data
    return d
end
function ElementDescriptionMixin:CreateCheckbox(text, isSelected, setSelected, data)
    local d = self:Add(newDescription("checkbox", text))
    d.isSelected, d.callback, d.data = isSelected, setSelected, data
    return d
end
function ElementDescriptionMixin:CreateTitle(text) return self:Add(newDescription("title", text)) end
function ElementDescriptionMixin:CreateDivider() return self:Add(newDescription("divider")) end
function ElementDescriptionMixin:CreateSpacer() return self:Add(newDescription("spacer")) end
function ElementDescriptionMixin:CreateTemplate() return self:Add(newDescription("spacer")) end
function ElementDescriptionMixin:QueueTitle(text) return self:CreateTitle(text) end
function ElementDescriptionMixin:QueueDivider() return self:CreateDivider() end
function ElementDescriptionMixin:QueueSpacer() return self:CreateSpacer() end

-- ── The open menu ────────────────────────────────────────────────────────────────────────────

-- MenuVariants: an addon's hooks for the default style and for drawing check boxes and radios.
MenuVariants = MenuVariants or {}
MenuVariants.GetDefaultMenuMixin = MenuVariants.GetDefaultMenuMixin or function() return nil end
MenuVariants.GetDefaultContextMenuMixin = MenuVariants.GetDefaultContextMenuMixin or function() return nil end

local ROW = 16
local open -- { frame, owner, description, generator }
local rows = {}

local function menuFrame()
    if open and open.frame then return open.frame end
    local f = CreateFrame("Frame", "ClassicAPIMenu", UIParent)
    f:SetFrameStrata("FULLSCREEN_DIALOG")
    f:EnableMouse(true)
    f:SetBackdrop({ bgFile = "Interface\\Tooltips\\UI-Tooltip-Background",
        edgeFile = "Interface\\Tooltips\\UI-Tooltip-Border", edgeSize = 12,
        insets = { left = 3, right = 3, top = 3, bottom = 3 } })
    f:SetBackdropColor(0, 0, 0, .9)
    f:Hide()
    return f
end

local MenuManager = {}
function MenuManager:CloseMenus()
    if open and open.frame then open.frame:Hide() end
    if open and open.owner and open.owner.OnMenuClosed then pcall(open.owner.OnMenuClosed, open.owner) end
    open = { frame = open and open.frame }
end
function MenuManager:GetOpenMenu() return open and open.frame and open.frame:IsShown() and open.frame or nil end
function MenuManager:IsAnyMenuOpen() return self:GetOpenMenu() ~= nil end

Menu = Menu or {}
function Menu.GetManager() return MenuManager end
function Menu.PopulateDescription(generator, owner, description)
    if generator then generator(owner, description) end
end

local function rowFrame(i, parent)
    local r = rows[i]
    if not r then
        r = CreateFrame("Button", nil, parent)
        r:SetHeight(ROW)
        r.text = r:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
        r.text:SetPoint("LEFT", r, "LEFT", 18, 0)
        r.text:SetJustifyH("LEFT")
        r.check = r:CreateTexture(nil, "OVERLAY")
        r.check:SetWidth(14); r.check:SetHeight(14)
        r.check:SetPoint("LEFT", r, "LEFT", 2, 0)
        r.check:SetTexture("Interface\\Buttons\\UI-CheckBox-Check")
        r.divider = r:CreateTexture(nil, "ARTWORK")
        r.divider:SetPoint("LEFT", r, "LEFT", 4, 0)
        r.divider:SetPoint("RIGHT", r, "RIGHT", -4, 0)
        r.divider:SetHeight(1)
        r.divider:SetTexture(.5, .5, .5, .8)
        r.highlight = r:CreateTexture(nil, "HIGHLIGHT")
        r.highlight:SetAllPoints(r)
        r.highlight:SetTexture(1, 1, 1, .15)
        -- AttachTexture / AttachFontString: regions that live until the row is drawn again
        r.attached = { textures = {}, fonts = {}, nt = 0, nf = 0 }
        function r.AttachTexture(self)
            local a = self.attached
            a.nt = a.nt + 1
            local t = a.textures[a.nt]
            if not t then t = self:CreateTexture(nil, "ARTWORK"); a.textures[a.nt] = t end
            t:ClearAllPoints(); t:SetTexture(nil); t:SetVertexColor(1, 1, 1, 1); t:Show()
            return t
        end
        function r.AttachFontString(self)
            local a = self.attached
            a.nf = a.nf + 1
            local fs = a.fonts[a.nf]
            if not fs then fs = self:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall"); a.fonts[a.nf] = fs end
            fs:ClearAllPoints(); fs:SetText(""); fs:SetTextColor(1, 1, 1); fs:Show()
            return fs
        end
        rows[i] = r
    end
    r:SetParent(parent)
    return r
end

local function render()
    local f = menuFrame()
    local d = open.description
    if open.style and not open.styled then
        Mixin(f, open.style)
        if f.Generate then pcall(f.Generate, f) end
        open.styled = true
    end
    local width, y, n = (d.minWidth or 120), 6, 0
    for _, e in ipairs(d.children) do
        n = n + 1
        local r = rowFrame(n, f)
        r:ClearAllPoints()
        r:SetPoint("TOPLEFT", f, "TOPLEFT", 4, -y)
        r:SetPoint("RIGHT", f, "RIGHT", -4, 0)
        r.description = e
        local a = r.attached
        for k = 1, a.nt do a.textures[k]:Hide() end
        for k = 1, a.nf do a.fonts[k]:Hide() end
        a.nt, a.nf = 0, 0
        r.fontString = nil
        r.text:Show()
        r.text:SetText(e.text or "")
        r.text:SetTextColor(1, 1, 1)
        r.check:Hide(); r.divider:Hide(); r.highlight:Show()
        local h = ROW
        if e.kind == "divider" then
            r.text:SetText(""); r.divider:Show(); r.highlight:Hide(); h = 7
        elseif e.kind == "spacer" then
            r.text:SetText(""); r.highlight:Hide(); h = 6
        elseif e.kind == "title" then
            r.text:SetTextColor(1, .82, 0); r.highlight:Hide()
        elseif e.kind == "radio" or e.kind == "checkbox" then
            local draw = e.kind == "radio" and MenuVariants.CreateRadio or MenuVariants.CreateCheckbox
            if draw then
                r.text:Hide()
                local ok, err = pcall(draw, e.text or "", r, function(data)
                    return e.isSelected and e.isSelected(data) and true or false
                end, e.data)
                if not ok then r.text:Show(); if e:IsSelected() then r.check:Show() end end
            elseif e:IsSelected() then
                r.check:Show()
            end
        end
        if not e:IsEnabled() then r.text:SetTextColor(.5, .5, .5) end
        r:SetHeight(h)
        local label = r.fontString or r.text
        local tw = (label:GetStringWidth() or 0) + 30
        if tw > width then width = tw end
        r:SetScript("OnClick", function()
            local desc = this.description
            if not desc:IsEnabled() or not desc.callback then return end
            local response = desc.callback(desc.data, { buttonName = arg1 }, desc)
            response = response or desc.response
            if desc.kind == "button" and response ~= MenuResponse.Open and response ~= MenuResponse.Refresh then
                MenuManager:CloseMenus()
            else
                render()
            end
            if open and open.owner and open.owner.UpdateSelectionText then open.owner:UpdateSelectionText() end
        end)
        for _, init in ipairs(e.initializers) do pcall(init, r, e, f) end
        r:Show()
        y = y + h
    end
    for i = n + 1, table.getn(rows) do rows[i]:Hide() end
    f:SetWidth(width)
    f:SetHeight(y + 6)
    f:Show()
end

local function openMenu(owner, generator, style, anchor)
    MenuManager:CloseMenus()
    local d = newDescription("root")
    if generator then generator(owner, d) end
    open = { frame = menuFrame(), owner = owner, description = d, generator = generator, style = style }
    local f = open.frame
    f:ClearAllPoints()
    if anchor then
        f:SetPoint("TOPLEFT", anchor, "BOTTOMLEFT", 0, -2)
    else
        local x, y = GetCursorPosition()
        local s = UIParent:GetEffectiveScale()
        f:SetPoint("TOPLEFT", UIParent, "BOTTOMLEFT", x / s, y / s)
    end
    render()
    return f
end

MenuUtil = MenuUtil or {}
function MenuUtil.CreateContextMenu(owner, generator)
    local style = owner and owner.menuMixin
    if type(style) == "string" then style = getglobal(style) end
    style = style or MenuVariants.GetDefaultContextMenuMixin()
    return openMenu(owner, generator, style, nil)
end
function MenuUtil.CreateRootMenuDescription(style)
    local d = newDescription("root")
    d.style = style
    return d
end
function MenuUtil.CreateButtonMenu(owner, ...) return MenuUtil.CreateContextMenu(owner, function(_, d)
    for i = 1, arg.n do local e = arg[i]; d:CreateButton(e[1], e[2]) end
end) end

-- ── Dropdown buttons ─────────────────────────────────────────────────────────────────────────

ButtonStateBehaviorMixin = ButtonStateBehaviorMixin or {}
function ButtonStateBehaviorMixin:OnLoad()
    self.__over, self.__down = false, false
end
function ButtonStateBehaviorMixin:IsOver() return self.__over end
function ButtonStateBehaviorMixin:IsDown() return self.__down end
function ButtonStateBehaviorMixin:OnButtonStateChanged() end

DropdownSelectionTextMixin = DropdownSelectionTextMixin or {}
function DropdownSelectionTextMixin:OnLoad() end
function DropdownSelectionTextMixin:SetDefaultText(t) self.defaultText = t; self:UpdateSelectionText() end
function DropdownSelectionTextMixin:OverrideText(t) self.overrideText = t; self:UpdateSelectionText() end
function DropdownSelectionTextMixin:SetSelectionTranslator(f) self.translator = f end
function DropdownSelectionTextMixin:UpdateSelectionText()
    if not self.Text then return end
    if self.overrideText then self.Text:SetText(self.overrideText); return end
    local d = newDescription("root")
    if self.menuGenerator then pcall(self.menuGenerator, self, d) end
    local selected
    for _, e in ipairs(d.children) do
        if (e.kind == "radio" or e.kind == "checkbox") and e:IsSelected() then
            selected = selected and (selected .. ", " .. (e.text or "")) or (e.text or "")
        end
    end
    self.Text:SetText(selected or self.defaultText or "")
end

DropdownButtonMixin = DropdownButtonMixin or {}
function DropdownButtonMixin:SetupMenu(generator)
    self.menuGenerator = generator
    if self.UpdateSelectionText then self:UpdateSelectionText() end
end
function DropdownButtonMixin:GenerateMenu()
    if self.UpdateSelectionText then self:UpdateSelectionText() end
    if self:IsMenuOpen() then render() end
end
function DropdownButtonMixin:IsMenuOpen()
    return open and open.owner == self and open.frame and open.frame:IsShown() and true or false
end
function DropdownButtonMixin:OpenMenu()
    local style = self.menuMixin
    if type(style) == "string" then style = getglobal(style) end
    style = style or MenuVariants.GetDefaultMenuMixin()
    openMenu(self, self.menuGenerator, style, self)
end
function DropdownButtonMixin:CloseMenu() if self:IsMenuOpen() then MenuManager:CloseMenus() end end
function DropdownButtonMixin:SetMenuOpen(o) if o then self:OpenMenu() else self:CloseMenu() end end

-- Make a frame a dropdown: the button half of a later client's DropdownButton.
function ClassicAPI_InitDropdownButton(f)
    if f.__dropdown then return end
    f.__dropdown = true
    for k, v in pairs(DropdownButtonMixin) do if f[k] == nil then f[k] = v end end
    for k, v in pairs(DropdownSelectionTextMixin) do if f[k] == nil then f[k] = v end end
    for k, v in pairs(ButtonStateBehaviorMixin) do if f[k] == nil then f[k] = v end end
    f:HookScript("OnClick", function(self)
        self = self or this
        if self:IsMenuOpen() then self:CloseMenu() else self:OpenMenu() end
    end)
    f:HookScript("OnEnter", function(self)
        self = self or this
        self.__over = true
        if self.OnButtonStateChanged then self:OnButtonStateChanged() end
    end)
    f:HookScript("OnLeave", function(self)
        self = self or this
        self.__over = false
        if self.OnButtonStateChanged then self:OnButtonStateChanged() end
    end)
end
