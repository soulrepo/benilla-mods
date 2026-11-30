-- The later clients' ScrollBox lists (ClassicAPI ships them; pfUI's config window is built on
-- them): ScrollBoxListMixin on a WowScrollBoxList frame, the linear, tree and grid views,
-- ScrollBarMixin, and ScrollUtil. The data providers are ref_data.lua's.
--
-- 1.12 frames do not clip their children, so a list shows the rows that fit inside it whole,
-- and hides the rest. Rows are pooled per view and re-initialized as they scroll in.

local function call(f, a, b, c) if f then return f(a, b, c) end end

-- ── Views ────────────────────────────────────────────────────────────────────────────────────

ScrollBoxListViewMixin = {}

function ScrollBoxListViewMixin:InitView(top, bottom, left, right, spacing)
    self.padTop, self.padBottom = top or 0, bottom or 0
    self.padLeft, self.padRight = left or 0, right or 0
    self.spacing = spacing or 0
    self.extent = 20
    self.pool = {}
    self.frameType = "Frame"
end

function ScrollBoxListViewMixin:SetPadding(top, bottom, left, right, spacing)
    self.padTop, self.padBottom = top or 0, bottom or 0
    self.padLeft, self.padRight = left or 0, right or 0
    self.spacing = spacing or self.spacing
end
function ScrollBoxListViewMixin:SetElementExtent(extent) self.extent = extent; self.extentCalc = nil end
function ScrollBoxListViewMixin:SetElementExtentCalculator(f) self.extentCalc = f end
function ScrollBoxListViewMixin:SetElementIndentCalculator(f) self.indentCalc = f end
function ScrollBoxListViewMixin:GetElementExtent() return self.extent end

-- SetElementInitializer(frameTypeOrTemplate, [template], initializer)
function ScrollBoxListViewMixin:SetElementInitializer(a, b, c)
    if c then
        self.frameType, self.template, self.initializer = a, b, c
    elseif type(b) == "function" then
        -- (template, initializer): a template name, or a bare frame type.
        local ok = pcall(CreateFrame, a)
        if ok then self.frameType, self.template = a, nil else self.frameType, self.template = "Frame", a end
        self.initializer = b
    end
end

-- SetElementResetter(function(frame, elementData)): run when a row leaves the view.
function ScrollBoxListViewMixin:SetElementResetter(f) self.resetter = f end

-- SetElementFactory(function(factory, elementData)): factory(template, initializer)
function ScrollBoxListViewMixin:SetElementFactory(f) self.factory = f end

function ScrollBoxListViewMixin:Acquire(box, data, key)
    local frameType, template, initializer = self.frameType, self.template, self.initializer
    if self.factory then
        self.factory(function(tpl, init)
            local ok = pcall(CreateFrame, tpl)
            if ok then frameType, template = tpl, nil else frameType, template = "Frame", tpl end
            initializer = init
        end, data)
    end
    local poolKey = tostring(frameType) .. "/" .. tostring(template)
    local pool = self.pool[poolKey]
    if not pool then pool = {}; self.pool[poolKey] = pool end
    local frame = table.remove(pool)
    if not frame then
        frame = CreateFrame(frameType, nil, box.ScrollTarget or box, template)
        frame.__poolKey = poolKey
    end
    frame.__initializer = initializer
    return frame
end

function ScrollBoxListViewMixin:Release(frame)
    if self.resetter then pcall(self.resetter, frame, frame.__elementData) end
    frame:Hide()
    frame:ClearAllPoints()
    frame.__elementData = nil
    local pool = self.pool[frame.__poolKey]
    if pool then table.insert(pool, frame) end
end

-- The elements to lay out, in order, with each one's indent (tree depth).
function ScrollBoxListViewMixin:Elements(provider)
    local out = {}
    if not provider then return out end
    if provider.GetRootNode then
        for _, node in provider:Enumerate(nil, nil, true) do
            table.insert(out, node)
        end
    else
        for _, data in provider:Enumerate() do
            table.insert(out, data)
        end
    end
    return out
end

function ScrollBoxListViewMixin:ExtentOf(index, data)
    if self.extentCalc then return self.extentCalc(index, data) or self.extent end
    return self.extent
end

function ScrollBoxListViewMixin:IndentOf(data)
    if self.indentCalc then return self.indentCalc(data) or 0 end
    if self.isTree and data.GetDepth then return (data:GetDepth() - 1) * (self.indent or 10) end
    return 0
end

-- Layout: each element's top offset, height and column (grid), and the content height.
function ScrollBoxListViewMixin:Layout(elements, width)
    local rows, y = {}, self.padTop
    local stride = self.stride or 1
    local n = table.getn(elements)
    local i = 1
    while i <= n do
        local rowExtent = 0
        for c = 0, stride - 1 do
            local e = elements[i + c]
            if not e then break end
            local h = self.elementHeight or self:ExtentOf(i + c, e)
            if h > rowExtent then rowExtent = h end
            rows[i + c] = { y = y, h = h, col = c }
        end
        y = y + rowExtent + self.spacing
        i = i + stride
    end
    if n > 0 then y = y - self.spacing end
    return rows, y + self.padBottom
end

function CreateScrollBoxListLinearView(top, bottom, left, right, spacing)
    local v = CreateFromMixins(ScrollBoxListViewMixin)
    v:InitView(top, bottom, left, right, spacing)
    return v
end

function CreateScrollBoxListTreeListView(indent, top, bottom, left, right, spacing)
    local v = CreateFromMixins(ScrollBoxListViewMixin)
    v:InitView(top, bottom, left, right, spacing)
    v.isTree = true
    v.indent = indent or 10
    return v
end

-- CreateScrollBoxListGridView(stride, top, bottom, left, right, horizontalSpacing, verticalSpacing)
function CreateScrollBoxListGridView(stride, top, bottom, left, right, hSpacing, vSpacing)
    local v = CreateFromMixins(ScrollBoxListViewMixin)
    v:InitView(top, bottom, left, right, vSpacing or 0)
    v.stride = math.max(1, stride or 1)
    v.hSpacing = hSpacing or 0
    function v:SetStride(s) self.stride = math.max(1, s or 1) end
    function v:SetElementSize(w, h) self.elementWidth, self.elementHeight = w, h end
    return v
end
ScrollBoxListViewMixin.SetElementSize = function(self, w, h) self.elementWidth, self.elementHeight = w, h end

-- ── ScrollBox ────────────────────────────────────────────────────────────────────────────────

ScrollBoxListMixin = CreateFromMixins(CallbackRegistryMixin)
ScrollBoxListMixin:GenerateCallbackEvents({ "OnScroll", "OnLayout", "OnDataRangeChanged",
    "OnAcquiredFrame", "OnReleasedFrame", "OnAllowScrollChanged" })
ScrollBoxListMixin.Event = ScrollBoxListMixin.Event

function ScrollBoxListMixin:OnLoad()
    CallbackRegistryMixin.OnLoad(self)
    self.offset = 0
    self.frames = {}
    if not self.ScrollTarget then
        self.ScrollTarget = CreateFrame("Frame", nil, self)
        self.ScrollTarget:SetAllPoints(self)
    end
    self:EnableMouseWheel(true)
    self:SetScript("OnMouseWheel", function()
        local box = this
        box:ScrollStepInDirection(-(arg1 or 0))
    end)
    self:SetScript("OnSizeChanged", function() this:MarkDirty() end)
    self:SetScript("OnShow", function() this:MarkDirty() end)
    self:SetScript("OnUpdate", function()
        if this.dirty then this.dirty = nil; this:FullUpdate() end
    end)
end

function ScrollBoxListMixin:Init(view)
    if not self.frames then ScrollBoxListMixin.OnLoad(self) end
    self.view = view
    view.box = self
    self:MarkDirty()
end
function ScrollBoxListMixin:GetView() return self.view end
function ScrollBoxListMixin:MarkDirty() self.dirty = true end

local PROVIDER_EVENTS = { "OnSizeChanged", "OnInsert", "OnRemove", "OnSort", "OnMove" }

function ScrollBoxListMixin:SetDataProvider(provider, retainScroll)
    if self.provider and self.provider.UnregisterCallback then
        for _, e in ipairs(PROVIDER_EVENTS) do pcall(self.provider.UnregisterCallback, self.provider, e, self) end
    end
    self.provider = provider
    if provider and provider.RegisterCallback then
        for _, e in ipairs(PROVIDER_EVENTS) do
            pcall(provider.RegisterCallback, provider, e, function() self:MarkDirty() end, self)
        end
    end
    if not retainScroll then self.offset = 0 end
    self:FullUpdate()
end
function ScrollBoxListMixin:RemoveDataProvider() self:SetDataProvider(nil) end
function ScrollBoxListMixin:ClearDataProvider() self:SetDataProvider(nil) end
function ScrollBoxListMixin:GetDataProvider() return self.provider end
function ScrollBoxListMixin:HasDataProvider() return self.provider ~= nil end
function ScrollBoxListMixin:FlushDataProvider() if self.provider then self.provider:Flush() end end

function ScrollBoxListMixin:GetVisibleExtent() return self:GetHeight() or 0 end
function ScrollBoxListMixin:GetExtent() return self.contentHeight or 0 end
function ScrollBoxListMixin:GetScrollRange() return math.max(0, self:GetExtent() - self:GetVisibleExtent()) end
function ScrollBoxListMixin:HasScrollableExtent() return self:GetScrollRange() > 0.5 end
function ScrollBoxListMixin:GetDerivedScrollOffset() return self.offset or 0 end
function ScrollBoxListMixin:GetScrollPercentage()
    local range = self:GetScrollRange()
    if range <= 0 then return 0 end
    return (self.offset or 0) / range
end
function ScrollBoxListMixin:GetVisibleExtentPercentage()
    local ext = self:GetExtent()
    if ext <= 0 then return 1 end
    return math.min(1, self:GetVisibleExtent() / ext)
end
function ScrollBoxListMixin:SetScrollPercentage(p)
    p = math.max(0, math.min(1, p or 0))
    self.offset = p * self:GetScrollRange()
    self:Layout()
end
function ScrollBoxListMixin:ScrollToBegin() self:SetScrollPercentage(0) end
function ScrollBoxListMixin:ScrollToEnd() self:FullUpdate(); self:SetScrollPercentage(1) end
function ScrollBoxListMixin:ScrollStepInDirection(dir)
    local step = (self.view and self.view.extent or 20) * 3
    local range = self:GetScrollRange()
    self.offset = math.max(0, math.min(range, (self.offset or 0) + dir * step))
    self:Layout()
end
function ScrollBoxListMixin:ScrollInDirection(p, dir) self:ScrollStepInDirection(dir) end

function ScrollBoxListMixin:FullUpdate()
    if not self.view then return end
    self.elements = self.view:Elements(self.provider)
    self.rows, self.contentHeight = self.view:Layout(self.elements, self:GetWidth() or 0)
    local range = self:GetScrollRange()
    if (self.offset or 0) > range then self.offset = range end
    self:Layout()
    self:TriggerEvent("OnDataRangeChanged")
end
ScrollBoxListMixin.Update = ScrollBoxListMixin.FullUpdate

function ScrollBoxListMixin:ReleaseAll()
    for data, frame in pairs(self.frames) do
        self.view:Release(frame)
        self.frames[data] = nil
    end
end

function ScrollBoxListMixin:Layout()
    local view = self.view
    if not view or not self.elements then return end
    local top, bottom = self.offset or 0, (self.offset or 0) + self:GetVisibleExtent()
    local width = (self:GetWidth() or 0) - view.padLeft - view.padRight
    local keep = {}
    for i, data in ipairs(self.elements) do
        local r = self.rows[i]
        if r and r.y >= top - 0.5 and r.y + r.h <= bottom + 0.5 then
            keep[data] = r
        end
    end
    for data, frame in pairs(self.frames) do
        if not keep[data] then
            view:Release(frame)
            self.frames[data] = nil
            self:TriggerEvent("OnReleasedFrame", frame, data)
        end
    end
    for data, r in pairs(keep) do
        local frame = self.frames[data]
        local fresh = false
        if not frame then
            frame = view:Acquire(self, data)
            self.frames[data] = frame
            fresh = true
        end
        frame.__elementData = data
        frame.GetElementData = frame.GetElementData or function(f) return f.__elementData end
        frame:ClearAllPoints()
        local indent = view:IndentOf(data)
        if view.stride and view.stride > 1 then
            local w = view.elementWidth or ((width - (view.stride - 1) * view.hSpacing) / view.stride)
            frame:SetWidth(w)
            frame:SetHeight(r.h)
            frame:SetPoint("TOPLEFT", self, "TOPLEFT", view.padLeft + r.col * (w + view.hSpacing), -(r.y - top))
        else
            frame:SetPoint("TOPLEFT", self, "TOPLEFT", view.padLeft + indent, -(r.y - top))
            frame:SetWidth(math.max(1, width - indent))
            frame:SetHeight(r.h)
        end
        if fresh or frame.__initializedFor ~= data then
            frame.__initializedFor = data
            call(frame.__initializer, frame, data)
            if fresh then self:TriggerEvent("OnAcquiredFrame", frame, data, true) end
        end
        frame:Show()
    end
    self:TriggerEvent("OnScroll", self:GetScrollPercentage())
    self:TriggerEvent("OnLayout")
end

function ScrollBoxListMixin:ReinitializeFrames()
    for data, frame in pairs(self.frames) do
        frame.__initializedFor = data
        call(frame.__initializer, frame, data)
    end
end
function ScrollBoxListMixin:ForEachFrame(f)
    for data, frame in pairs(self.frames) do f(frame, data) end
end
function ScrollBoxListMixin:FindFrame(data) return self.frames[data] end
function ScrollBoxListMixin:FindFrameByPredicate(pred)
    for data, frame in pairs(self.frames) do if pred(frame, data) then return frame end end
end
function ScrollBoxListMixin:EnumerateFrames() return pairs(self.frames) end
function ScrollBoxListMixin:GetFrames()
    local out = {}
    for _, f in pairs(self.frames) do table.insert(out, f) end
    return out
end

-- ScrollToElementData(data[, alignment]): bring the element into view (top by default).
function ScrollBoxListMixin:ScrollToElementData(data, align)
    self:FullUpdate()
    for i, e in ipairs(self.elements or {}) do
        if e == data or (e.GetData and e:GetData() == data) then
            local r = self.rows[i]
            local target = r.y
            if align == ScrollBoxConstants and ScrollBoxConstants.AlignCenter then
                target = r.y - (self:GetVisibleExtent() - r.h) / 2
            end
            self.offset = math.max(0, math.min(self:GetScrollRange(), target))
            self:Layout()
            return self.frames[e]
        end
    end
end
function ScrollBoxListMixin:ScrollToElementDataIndex(i)
    local e = self.elements and self.elements[i]
    if e then return self:ScrollToElementData(e) end
end
function ScrollBoxListMixin:ScrollToNearest(...) return self:ScrollToElementData(unpack(arg)) end

ScrollBoxConstants = ScrollBoxConstants or {
    AlignBegin = 0, AlignCenter = 0.5, AlignEnd = 1, AlignNearest = -1,
    UpdateQueued = false, UpdateImmediately = true, RetainScrollPosition = true, DiscardScrollPosition = false,
}

-- ── ScrollBar ────────────────────────────────────────────────────────────────────────────────

ScrollBarMixin = CreateFromMixins(CallbackRegistryMixin)
ScrollBarMixin:GenerateCallbackEvents({ "OnScroll", "OnAllowScrollChanged" })

function ScrollBarMixin:OnLoad()
    CallbackRegistryMixin.OnLoad(self)
    self.pct, self.visiblePct = 0, 1
    local track, thumb = self.Track or self, self.Track and self.Track.Thumb or self.Thumb
    self.track, self.thumb = track, thumb
    if thumb then
        thumb:EnableMouse(true)
        thumb:SetScript("OnMouseDown", function()
            local bar = self
            local _, y = GetCursorPosition()
            bar.drag = { y = y / (UIParent:GetEffectiveScale() or 1), pct = bar.pct }
            bar:SetScript("OnUpdate", function()
                local b = this
                if not b.drag then return end
                local _, cy = GetCursorPosition()
                cy = cy / (UIParent:GetEffectiveScale() or 1)
                local free = (b.track:GetHeight() or 0) - (b.thumb:GetHeight() or 0)
                if free > 0 then
                    b:SetScrollPercentage(b.drag.pct + (b.drag.y - cy) / free, true)
                end
            end)
        end)
        thumb:SetScript("OnMouseUp", function()
            self.drag = nil
            self:SetScript("OnUpdate", nil)
        end)
    end
    self:EnableMouseWheel(true)
    self:SetScript("OnMouseWheel", function()
        local b = this
        b:SetScrollPercentage(b.pct - (arg1 or 0) * math.max(0.05, b.visiblePct / 3), true)
    end)
end

function ScrollBarMixin:Update()
    local track, thumb = self.track, self.thumb
    if not thumb or not track then return end
    local h = track:GetHeight() or 0
    local th = math.max(10, h * (self.visiblePct or 1))
    thumb:SetHeight(th)
    thumb:ClearAllPoints()
    thumb:SetPoint("TOP", track, "TOP", 0, -((h - th) * (self.pct or 0)))
    local scrollable = (self.visiblePct or 1) < 1
    if self.hideIfUnscrollable then
        if scrollable then self:Show() else self:Hide() end
    end
end
function ScrollBarMixin:SetScrollPercentage(p, fromUser)
    self.pct = math.max(0, math.min(1, p or 0))
    self:Update()
    if fromUser then self:TriggerEvent("OnScroll", self.pct) end
end
function ScrollBarMixin:GetScrollPercentage() return self.pct or 0 end
function ScrollBarMixin:SetVisibleExtentPercentage(p) self.visiblePct = p or 1; self:Update() end
function ScrollBarMixin:GetVisibleExtentPercentage() return self.visiblePct or 1 end
function ScrollBarMixin:SetHideIfUnscrollable(b) self.hideIfUnscrollable = b; self:Update() end
function ScrollBarMixin:HasScrollableExtent() return (self.visiblePct or 1) < 1 end

-- ── ScrollUtil ───────────────────────────────────────────────────────────────────────────────

ScrollUtil = ScrollUtil or {}

local function ensure_bar(bar)
    if bar and not bar.track then
        Mixin(bar, ScrollBarMixin)
        ScrollBarMixin.OnLoad(bar)
    end
end

function ScrollUtil.RegisterScrollBoxWithScrollBar(box, bar)
    ensure_bar(bar)
    if not box.GetScrollPercentage then Mixin(box, ScrollBoxListMixin); ScrollBoxListMixin.OnLoad(box) end
    box:RegisterCallback("OnScroll", function()
        bar:SetVisibleExtentPercentage(box:GetVisibleExtentPercentage())
        bar:SetScrollPercentage(box:GetScrollPercentage())
    end, bar)
    bar:RegisterCallback("OnScroll", function(_, p) box:SetScrollPercentage(p) end, box)
end

function ScrollUtil.InitScrollBoxListWithScrollBar(box, bar, view)
    if not box.frames then Mixin(box, ScrollBoxListMixin); ScrollBoxListMixin.OnLoad(box) end
    box:Init(view)
    ScrollUtil.RegisterScrollBoxWithScrollBar(box, bar)
end
ScrollUtil.InitScrollBoxWithScrollBar = ScrollUtil.InitScrollBoxListWithScrollBar

-- A plain ScrollFrame driven by the bar: its vertical scroll as the percentage.
function ScrollUtil.InitScrollFrameWithScrollBar(sf, bar)
    ensure_bar(bar)
    local function sync()
        local range = sf:GetVerticalScrollRange() or 0
        local h = sf:GetHeight() or 0
        bar:SetVisibleExtentPercentage((range + h) > 0 and h / (range + h) or 1)
        bar:SetScrollPercentage(range > 0 and (sf:GetVerticalScroll() or 0) / range or 0)
    end
    bar:RegisterCallback("OnScroll", function(_, p)
        sf:SetVerticalScroll((sf:GetVerticalScrollRange() or 0) * p)
    end, sf)
    sf:EnableMouseWheel(true)
    sf:SetScript("OnMouseWheel", function()
        local range = sf:GetVerticalScrollRange() or 0
        local v = math.max(0, math.min(range, (sf:GetVerticalScroll() or 0) - (arg1 or 0) * 30))
        sf:SetVerticalScroll(v)
        sync()
    end)
    sf:SetScript("OnScrollRangeChanged", function() sync() end)
    sync()
end

BaseScrollBoxEvents = BaseScrollBoxEvents or {
    OnScroll = "OnScroll", OnLayout = "OnLayout", OnAllowScrollChanged = "OnAllowScrollChanged",
    OnSizeChanged = "OnSizeChanged",
}

-- ── ScrollingEditBox ─────────────────────────────────────────────────────────────────────────
-- The template's ScrollBox is a ScrollFrame around the edit box that answers the ScrollBox
-- calls a scroll bar makes (percentages, OnScroll).

ScrollingEditBoxScrollMixin = CreateFromMixins(CallbackRegistryMixin)
ScrollingEditBoxScrollMixin:GenerateCallbackEvents({ "OnScroll", "OnLayout", "OnAllowScrollChanged" })

function ScrollingEditBoxScrollMixin:OnLoad()
    if self.__editScroll then return end
    self.__editScroll = true
    CallbackRegistryMixin.OnLoad(self)
    self:EnableMouseWheel(true)
    self:SetScript("OnMouseWheel", function() this:ScrollStepInDirection(-(arg1 or 0)) end)
    self:SetScript("OnScrollRangeChanged", function() this:FullUpdate() end)
    self:SetScript("OnSizeChanged", function() this:FullUpdate() end)
    self:SetScript("OnMouseDown", function() if this.EditBox then this.EditBox:SetFocus() end end)
end
function ScrollingEditBoxScrollMixin:GetScrollRange() return self:GetVerticalScrollRange() or 0 end
function ScrollingEditBoxScrollMixin:GetVisibleExtent() return self:GetHeight() or 0 end
function ScrollingEditBoxScrollMixin:GetExtent() return self:GetScrollRange() + self:GetVisibleExtent() end
function ScrollingEditBoxScrollMixin:HasScrollableExtent() return self:GetScrollRange() > 0.5 end
function ScrollingEditBoxScrollMixin:GetDerivedScrollOffset() return self:GetVerticalScroll() or 0 end
function ScrollingEditBoxScrollMixin:GetScrollPercentage()
    local range = self:GetScrollRange()
    if range <= 0 then return 0 end
    return (self:GetVerticalScroll() or 0) / range
end
function ScrollingEditBoxScrollMixin:GetVisibleExtentPercentage()
    local ext = self:GetExtent()
    if ext <= 0 then return 1 end
    return math.min(1, self:GetVisibleExtent() / ext)
end
function ScrollingEditBoxScrollMixin:SetScrollPercentage(p)
    p = math.max(0, math.min(1, p or 0))
    self:SetVerticalScroll(p * self:GetScrollRange())
    self:TriggerEvent("OnScroll", p)
end
function ScrollingEditBoxScrollMixin:ScrollStepInDirection(dir)
    local range = self:GetScrollRange()
    if range <= 0 then return end
    local v = math.max(0, math.min(range, (self:GetVerticalScroll() or 0) + (dir or 0) * 30))
    self:SetVerticalScroll(v)
    self:TriggerEvent("OnScroll", v / range)
end
function ScrollingEditBoxScrollMixin:ScrollInDirection(p, dir) self:ScrollStepInDirection(dir) end
function ScrollingEditBoxScrollMixin:ScrollToBegin() self:SetScrollPercentage(0) end
function ScrollingEditBoxScrollMixin:ScrollToEnd() self:FullUpdate(); self:SetScrollPercentage(1) end
function ScrollingEditBoxScrollMixin:FullUpdate()
    local eb = self.EditBox
    local w = self:GetWidth()
    if eb and w and w > 0 then eb:SetWidth(w) end
    if self.UpdateScrollChildRect then self:UpdateScrollChildRect() end
    local range = self:GetScrollRange()
    if (self:GetVerticalScroll() or 0) > range then self:SetVerticalScroll(range) end
    self:TriggerEvent("OnScroll", self:GetScrollPercentage())
end
ScrollingEditBoxScrollMixin.Update = ScrollingEditBoxScrollMixin.FullUpdate
function ScrollingEditBoxScrollMixin:Layout() self:FullUpdate() end
function ScrollingEditBoxScrollMixin:SetInterpolateScroll() end
function ScrollingEditBoxScrollMixin:GetScrollTarget() return self.EditBox end

ScrollingEditBoxMixin = CreateFromMixins(CallbackRegistryMixin)
ScrollingEditBoxMixin:GenerateCallbackEvents({ "OnTabPressed", "OnTextChanged", "OnCursorChanged",
    "OnFocusGained", "OnFocusLost", "OnEnterPressed", "OnEscapePressed" })

function ScrollingEditBoxMixin:OnLoad()
    if self.__editBoxLoaded then return end
    self.__editBoxLoaded = true
    CallbackRegistryMixin.OnLoad(self)
    local box = self:GetScrollBox()
    if box and not box.__editScroll then Mixin(box, ScrollingEditBoxScrollMixin); box:OnLoad() end
    local eb = self:GetEditBox()
    if not eb then return end
    local owner = self
    eb:SetAutoFocus(false)
    if self.maxLetters and self.maxLetters > 0 then eb:SetMaxLetters(self.maxLetters) end
    if self.fontName and _G[self.fontName] then eb:SetFontObject(_G[self.fontName]) end
    if self.textColor then eb:SetTextColor(self.textColor:GetRGB()) end
    eb:SetScript("OnTextChanged", function()
        box:FullUpdate()
        owner:TriggerEvent("OnTextChanged", eb, arg1)
    end)
    eb:SetScript("OnEscapePressed", function()
        eb:ClearFocus()
        owner:TriggerEvent("OnEscapePressed", eb)
    end)
    eb:SetScript("OnEnterPressed", function() owner:TriggerEvent("OnEnterPressed", eb) end)
    eb:SetScript("OnTabPressed", function() owner:TriggerEvent("OnTabPressed", eb) end)
    eb:SetScript("OnEditFocusGained", function() owner:TriggerEvent("OnFocusGained", eb) end)
    eb:SetScript("OnEditFocusLost", function() owner:TriggerEvent("OnFocusLost", eb) end)
    eb:SetScript("OnCursorChanged", function()
        -- keep the caret's line in view: arg2 is its y (negative, from the top), arg4 its height
        local y, h = -(arg2 or 0), arg4 or 0
        local top = box:GetVerticalScroll() or 0
        local view = box:GetHeight() or 0
        if y < top then
            box:SetVerticalScroll(y)
        elseif y + h > top + view then
            box:SetVerticalScroll(math.min(box:GetScrollRange(), y + h - view))
        end
        owner:TriggerEvent("OnCursorChanged", eb, arg1, arg2, arg3, arg4)
    end)
    box:FullUpdate()
end
function ScrollingEditBoxMixin:GetScrollBox() return self.ScrollBox end
function ScrollingEditBoxMixin:GetEditBox() return self.ScrollBox and self.ScrollBox.EditBox end
function ScrollingEditBoxMixin:SetText(text) self:GetEditBox():SetText(text or "") end
function ScrollingEditBoxMixin:GetText() return self:GetEditBox():GetText() end
ScrollingEditBoxMixin.GetInputText = ScrollingEditBoxMixin.GetText
function ScrollingEditBoxMixin:ClearText() self:SetText("") end
function ScrollingEditBoxMixin:SetFocus() self:GetEditBox():SetFocus() end
function ScrollingEditBoxMixin:ClearFocus() self:GetEditBox():ClearFocus() end
function ScrollingEditBoxMixin:HasFocus() local eb = self:GetEditBox(); return eb.HasFocus and eb:HasFocus() end
function ScrollingEditBoxMixin:SetFontObject(font) self:GetEditBox():SetFontObject(font) end
function ScrollingEditBoxMixin:GetFontObject() local eb = self:GetEditBox(); return eb.GetFontObject and eb:GetFontObject() end
function ScrollingEditBoxMixin:SetTextColor(r, g, b, a) self:GetEditBox():SetTextColor(r, g, b, a) end
function ScrollingEditBoxMixin:SetCursorPosition(pos)
    local eb = self:GetEditBox()
    if eb.SetCursorPosition then eb:SetCursorPosition(pos) end
end
function ScrollingEditBoxMixin:GetCursorPosition()
    local eb = self:GetEditBox()
    return eb.GetCursorPosition and eb:GetCursorPosition() or 0
end
function ScrollingEditBoxMixin:SetEnabled(on)
    local eb = self:GetEditBox()
    if on then eb:EnableMouse(true) else eb:ClearFocus(); eb:EnableMouse(false) end
end
function ScrollingEditBoxMixin:SetTextInsets(l, r, t, b) self:GetEditBox():SetTextInsets(l, r, t, b) end
function ScrollingEditBoxMixin:SetDefaultText() end
function ScrollingEditBoxMixin:SetDefaultTextEnabled() end
function ScrollingEditBoxMixin:SetInterpolateScroll() end
function ScrollingEditBoxMixin:ScrollToBegin() self:GetScrollBox():ScrollToBegin() end
function ScrollingEditBoxMixin:ScrollToEnd() self:GetScrollBox():ScrollToEnd() end
