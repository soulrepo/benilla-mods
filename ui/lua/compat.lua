-- Small ClassicAPI globals the installed addons reach for. Lua 5.0.

-- hooksecurefunc([table,] name, hook): run `hook` after the function, with its arguments,
-- keeping the function's own returns. Functions in the forbidden set are refused by identity
-- (HookSecureFunc.cpp, 3.80.2's check): the Lua libraries as they stand before the game API,
-- what setsecurehookforbidden adds, and the registrations ClassicAPI marks.
do
    local forbidden = setmetatable({}, { __mode = "k" })
    local function mark(f) if type(f) == "function" then forbidden[f] = true end end
    for _, lib in ipairs({ "string", "table", "math", "bit", "coroutine" }) do
        local t = getglobal(lib)
        if type(t) == "table" then for _, f in pairs(t) do mark(f) end end
    end
    local NAMES = { "assert", "collectgarbage", "dofile", "error", "gcinfo", "getfenv",
        "getmetatable", "loadfile", "loadlib", "loadstring", "next", "pcall", "print", "rawequal",
        "rawget", "rawset", "require", "setfenv", "setmetatable", "tonumber", "tostring", "type",
        "unpack", "xpcall", "ipairs", "pairs", "select", "securecall", "securecallfunction",
        "secureexecuterange", "Mixin", "CreateFromMixins", "mapvalues", "scrub", "wipe",
        "strlenutf8", "strcmputf8i", "strsplittable", "difftime" }
    -- Some of these are defined by later files, so a name also counts as the function it holds
    -- when hooksecurefunc runs.
    for _, name in ipairs(NAMES) do mark(getglobal(name)) end
    local function is_forbidden(f)
        if forbidden[f] then return true end
        local G = getfenv(0)
        for _, name in ipairs(NAMES) do
            if rawget(G, name) == f then forbidden[f] = true; return true end
        end
        return false
    end
    function hooksecurefunc(t, name, hook)
        if type(t) ~= "table" then t, name, hook = getfenv(0), t, name end
        if (type(name) ~= "string" and type(name) ~= "number") or type(hook) ~= "function" then
            error("Usage: hooksecurefunc([table,] \"function\", hookfunc)", 2)
        end
        name = tostring(name)
        local orig = t[name]
        if type(orig) == "function" and is_forbidden(orig) then
            error("hooksecurefunc(): " .. name .. " is forbidden for hooking", 2)
        end
        if type(orig) ~= "function" then
            error("hooksecurefunc(): " .. name .. " is not a function", 2)
        end
        rawset(t, name, function(...)
            local r = { orig(unpack(arg)) }
            hook(unpack(arg))
            return unpack(r)
        end)
    end
    -- setsecurehookforbidden(func): hooksecurefunc refuses `func` from now on.
    function setsecurehookforbidden(f)
        if type(f) ~= "function" then error("Usage: setsecurehookforbidden(function)", 2) end
        forbidden[f] = true
    end
    mark(hooksecurefunc)
    mark(setsecurehookforbidden)
end

-- Script handlers get the later clients' arguments: ClassicAPI calls a handler as
-- handler(self, ...) (OnEvent: self, event, ...), where 1.12 calls it with none and sets `this`,
-- `event` and arg1..argN. The core's invoke_with_globals passes (self, ...) / (self, event, ...)
-- natively without a Lua wrapper closure; `raw` only tracks scripts 1.12 lacks (emulated tooltip
-- scripts and OnEnable/OnDisable).
local raw = setmetatable({}, { __mode = "k" })

-- The later clients' tooltip scripts, fired after the 1.12 setters that fill a tooltip.
EMULATED = {
    OnTooltipSetItem = { "SetBagItem", "SetInventoryItem", "SetHyperlink", "SetLootItem",
        "SetMerchantItem", "SetQuestItem", "SetQuestLogItem", "SetTradeSkillItem", "SetCraftItem",
        "SetAuctionItem", "SetAuctionSellItem", "SetInboxItem", "SetSendMailItem",
        "SetTradePlayerItem", "SetTradeTargetItem", "SetBuybackItem", "SetLootRollItem" },
    OnTooltipSetUnit = { "SetUnit" },
    OnTooltipSetSpell = { "SetSpell", "SetTrainerService", "SetPetAction" },
    -- Fired by SetFrameStack itself (below), so no setter to follow.
    OnTooltipSetFrameStack = {},
}

-- The script handler a tooltip holds for one of the scripts above, as SetScript kept it.
function __classicapi_tooltip_script(tt, script)
    local per = raw[tt]
    return per and per[script]
end
local hooked = setmetatable({}, { __mode = "k" })

function hook_setters(tooltip, script)
    local done = hooked[tooltip]
    if not done then done = {}; hooked[tooltip] = done end
    for _, setter in ipairs(EMULATED[script]) do
        local key = script .. setter
        local orig = tooltip[setter]
        if type(orig) == "function" and not done[key] then
            done[key] = true
            -- the setter's own return values, however many it gives
            local function after(tt, ...)
                local per = raw[tt]
                local h = per and per[script]
                -- OnTooltipSetItem runs when an item was built, with the GUID of the item object
                -- as its argument, nil for an item that has none (tooltip/SetEvents.cpp FireItem).
                local built, guid = true, nil
                if script == "OnTooltipSetItem" and type(h) == "function" then
                    built, guid = __classicapi_tip_item(tt)
                end
                if built and type(h) == "function" then
                    local saved, saved1 = this, arg1
                    this, arg1 = tt, guid
                    local ok, err = pcall(h, tt, guid)
                    this, arg1 = saved, saved1
                    if not ok and geterrorhandler then geterrorhandler()(err) end
                end
                return ...
            end
            tooltip[setter] = function(tt, ...) return after(tt, orig(tt, ...)) end
        end
    end
end

local function patch_scripts(methods)
    local stockSet, stockGet = methods.SetScript, methods.GetScript
    if not stockSet or methods.__classicapi_scripts then return end
    methods.__classicapi_scripts = true
    methods.SetScript = function(self, script, f)
        local per = raw[self]
        if not per then per = {}; raw[self] = per end
        per[script] = f
        if EMULATED[script] then
            -- A tooltip script 1.12 lacks: run it after the tooltip's own setters instead.
            hook_setters(self, script)
            return
        end
        local ok, err = pcall(stockSet, self, script, f)
        if not ok then
            -- A script this kind lacks in 1.12 (a Button's OnEnable): kept for GetScript, and
            -- OnEnable / OnDisable run from Enable / Disable below.
            if string.find(tostring(err), "have a", 1, true) then return end
            error(err, 2)
        end
    end
    methods.GetScript = function(self, script)
        local per = raw[self]
        local h = per and per[script]
        if EMULATED[script] then return h end
        local ok, stock = pcall(stockGet, self, script)
        if not ok then return h end
        -- The handler as it was set, while the frame still holds one (a handler that failed to
        -- compile reads nil, as 1.12's does).
        if stock ~= nil and h ~= nil then return h end
        return stock
    end
    for method_name, script_name in pairs({ Enable = "OnEnable", Disable = "OnDisable" }) do
        local name, script = method_name, script_name
        local stock = methods[name]
        if stock and methods.IsEnabled then
            local want = name == "Enable"
            methods[name] = function(self, a1, a2)
                local was = self.IsEnabled and self:IsEnabled() and true or false
                stock(self, a1, a2)
                local per = raw[self]
                local h = per and per[script]
                if h and was ~= want then
                    local saved = this
                    this = self
                    local ok, err = pcall(h, self)
                    this = saved
                    if not ok and geterrorhandler then geterrorhandler()(err) end
                end
            end
        end
    end
    if not methods.HookScript then
        methods.HookScript = function(self, script, hook)
            local ok, prev = pcall(self.GetScript, self, script)
            if not ok then prev = nil end
            -- The extrinsic binding: SetScript's path, and true (3.80.2's HookScript).
            if type(prev) ~= "function" then
                self:SetScript(script, hook)
                return true
            end
            -- A handler set in XML or by a 1.12 addon reads the globals; one set through
            -- SetScript here takes the arguments. Calling it with them suits both.
            self:SetScript(script, function(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
                prev(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
                return hook(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
            end)
            return true
        end
    end
end

-- Frame:RegisterUnitEvent(event, unit...): the event for those units only (core tick.rs filter).
do
    local KINDS = { "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
        "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel",
        "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap" }
    for _, kind in ipairs(KINDS) do
        local ok, f = pcall(CreateFrame, kind)
        local methods = ok and f and getmetatable(f) and getmetatable(f).__index
        if type(methods) == "table" then
            if not methods.__classicapi_unit_events then
                methods.__classicapi_unit_events = true
                -- RegisterUnitEvent(event, unit...): the event, heard for those units only (arg1);
                -- Unregister* drop the filter with the registration.
                methods.RegisterUnitEvent = function(self, event, ...)
                    local r = self:RegisterEvent(event)
                    __classicapi_unit_event(self, event, unpack(arg))
                    return r
                end
                local unregister, unregisterAll = methods.UnregisterEvent, methods.UnregisterAllEvents
                if unregister then
                    methods.UnregisterEvent = function(self, event)
                        __classicapi_unit_event_clear(self, event)
                        return unregister(self, event)
                    end
                end
                if unregisterAll then
                    methods.UnregisterAllEvents = function(self)
                        __classicapi_unit_event_clear(self)
                        return unregisterAll(self)
                    end
                end
            end
            patch_scripts(methods)
            -- Register/UnregisterGUIDEvent(event, guid...): the event, unfiltered (see above);
            -- an event 1.12 lacks registers nothing rather than raising.
            methods.RegisterGUIDEvent = methods.RegisterGUIDEvent
                or function(self, event) pcall(self.RegisterEvent, self, event) end
            methods.UnregisterGUIDEvent = methods.UnregisterGUIDEvent
                or function(self, event) pcall(self.UnregisterEvent, self, event) end
            -- SetResizeBounds(minW, minH[, maxW, maxH]) over 1.12's SetMinResize/SetMaxResize.
            if not methods.SetResizeBounds and methods.SetMinResize then
                methods.SetResizeBounds = function(self, minW, minH, maxW, maxH)
                    self:SetMinResize(minW or 0, minH or 0)
                    if maxW and maxH and self.SetMaxResize then self:SetMaxResize(maxW, maxH) end
                end
            end
        end
        if ok and f and f.Hide then f:Hide() end
    end
end

-- C_Item.GetItemSetID(item): no item-set column reaches this half yet; nil is "not in a set".
C_Item.GetItemSetID = C_Item.GetItemSetID or function() return nil end

-- securecallfunction(f, ...) / securecall(f, ...): call f; an error goes to the error handler
-- and the caller goes on (pfUI loads each module and skin this way, so one failing module does
-- not stop the rest). 1.12 has no taint.
if not securecallfunction then
    function securecallfunction(f, ...)
        local r = { pcall(f, unpack(arg)) }
        if not r[1] then
            local handler = geterrorhandler and geterrorhandler()
            if handler then handler(r[2]) end
            return
        end
        table.remove(r, 1)
        return unpack(r)
    end
end
if not securecall then
    function securecall(f, ...)
        if type(f) == "string" then f = getglobal(f) end
        return securecallfunction(f, unpack(arg))
    end
end

-- Region helpers every later client's region has: SetSize/GetSize, on frames, textures and font
-- strings alike.
do
    local function noop() end
    local function add(methods)
        if type(methods) ~= "table" then return end
        -- Later clients' widget methods every region and frame answers.
        -- SetPoint(point), SetPoint(point, x, y), SetPoint(point, rel, x, y): later clients
        -- fill in the parent, the same point and zero offsets.
        if methods.SetPoint and not methods.__classicapi_setpoint then
            methods.__classicapi_setpoint = true
            local stockSetPoint = methods.SetPoint
            methods.SetPoint = function(self, point, a, b, c, d)
                if a == nil and b == nil then
                    return stockSetPoint(self, point, self:GetParent(), point, 0, 0)
                elseif type(a) == "number" then
                    return stockSetPoint(self, point, self:GetParent(), point, a, b or 0)
                elseif type(b) == "number" then
                    return stockSetPoint(self, point, a, point, b, c or 0)
                elseif b == nil and c == nil then
                    return stockSetPoint(self, point, a, point, 0, 0)
                end
                return stockSetPoint(self, point, a, b, c, d)
            end
        end
        methods.SetShown = methods.SetShown or function(self, shown)
            if shown then self:Show() else self:Hide() end
        end
        methods.GetUnscaledWidth = methods.GetUnscaledWidth or function(self) return self:GetWidth() end
        methods.GetUnscaledHeight = methods.GetUnscaledHeight or function(self) return self:GetHeight() end
        methods.SetIgnoreParentAlpha = methods.SetIgnoreParentAlpha or noop
        -- IsMouseOver([top, bottom, left, right]): the cursor inside the region's rect, each edge
        -- moved out by its offset (top and right up and right, bottom and left down and left).
        methods.IsMouseOver = methods.IsMouseOver or __classicapi_is_mouse_over
        methods.SetIgnoreParentScale = methods.SetIgnoreParentScale or noop
        methods.SetSnapToPixelGrid = methods.SetSnapToPixelGrid or noop
        methods.SetTexelSnappingBias = methods.SetTexelSnappingBias or noop
        methods.SetPropagateKeyboardInput = methods.SetPropagateKeyboardInput or noop
        if methods.SetTextFontObject and not methods.SetNormalFontObject then
            methods.SetNormalFontObject = function(self, font) return self:SetTextFontObject(font) end
            methods.GetNormalFontObject = methods.GetNormalFontObject
                or function(self) return self.GetTextFontObject and self:GetTextFontObject() end
        end
        if methods.SetText and methods.GetStringWidth then
            methods.SetTextToFit = methods.SetTextToFit or function(self, text)
                self:SetText(text)
                self:SetWidth(self:GetStringWidth())
            end
            methods.GetUnboundedStringWidth = methods.GetUnboundedStringWidth
                or function(self) return self:GetStringWidth() end
        end
        if methods.SetText then
            methods.SetFormattedText = methods.SetFormattedText
                or function(self, fmt, ...) self:SetText(string.format(fmt, unpack(arg))) end
        end
        if methods.SetTexture then
            -- the method table's own SetTexture: an addon that replaces a texture's SetTexture
            -- with one calling SetColorTexture (pfUI's skins do) must not loop
            local stockSetTexture = methods.SetTexture
            methods.SetColorTexture = methods.SetColorTexture
                or function(self, r, g, b, a) stockSetTexture(self, r, g, b, a or 1) end
            methods.SetColorFill = methods.SetColorFill
                or function(self, r, g, b, a) stockSetTexture(self, r, g, b, a or 1) end
            methods.SetAtlas = methods.SetAtlas or noop
            methods.GetAtlas = methods.GetAtlas or noop
        end
        if methods.SetStatusBarColor then
            methods.SetColorFill = methods.SetColorFill
                or function(self, r, g, b, a) self:SetStatusBarColor(r, g, b, a or 1) end
        end
        methods.SetSize = methods.SetSize or function(self, w, h)
            self:SetWidth(w)
            self:SetHeight(h or w)
        end
        methods.GetSize = methods.GetSize or function(self)
            return self:GetWidth(), self:GetHeight()
        end
    end
    local host = CreateFrame("Frame")
    host:Hide()
    for _, kind in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
        "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel",
        "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap" }) do
        local ok, f = pcall(CreateFrame, kind)
        if ok and f then
            add(getmetatable(f) and getmetatable(f).__index)
            if f.Hide then f:Hide() end
        end
    end
    local tex = host:CreateTexture()
    add(getmetatable(tex) and getmetatable(tex).__index)
    local fs = host:CreateFontString()
    add(getmetatable(fs) and getmetatable(fs).__index)
end

-- The ClassicAPI table: the DLL's own copies, which addons read so another addon replacing a
-- global cannot change them.
ClassicAPI = ClassicAPI or {}
ClassicAPI.strsplit = ClassicAPI.strsplit or strsplit

-- Ace2 libraries probe for a 5.1 client with `loadstring("return function(...) return ... end")`
-- and, on one, expect the 5.1-era AceLibrary to be loaded already. The parser patch makes the
-- probe compile here, which sent Puppeteer's Ace2 down that path; that exact probe keeps failing,
-- as it does for these libraries on the real client.
do
    local stock = loadstring
    function loadstring(src, name)
        if type(src) == "string" and string.find(src, "^%s*return%s+function%s*%(%s*%.%.%.%s*%)%s*return%s+%.%.%.%s+end%s*$") then
            return nil, "[string \"" .. src .. "\"]:1: unexpected symbol near `...'"
        end
        return stock(src, name)
    end
end

-- IsLoggedIn(): true once PLAYER_LOGIN has fired for this UI, false before.
do
    local logged = false
    local f = CreateFrame("Frame")
    f:RegisterEvent("PLAYER_LOGIN")
    f:SetScript("OnEvent", function() logged = true end)
    function IsLoggedIn() return logged end
end

-- GameTooltip:GetItem() -> name, link; GetUnit() -> name, unit; GetSpell() -> name, rank, id.
-- 1.12 tooltips cannot say what they show, so each setter records it as it fills the tooltip.
do
    local ok, tt = pcall(CreateFrame, "GameTooltip")
    local methods = ok and tt and getmetatable(tt) and getmetatable(tt).__index
    if type(methods) == "table" and not methods.GetItem then
        -- SetSpellByID(spellID [, isPet [, showSubtext]]): any spell's tooltip (docs/API.md).
        methods.SetSpellByID = methods.SetSpellByID or function(self, id, isPet, showSubtext)
            if type(id) ~= "number" or id < 0 then
                error("Usage: " .. (self:GetName() or "GameTooltip") .. ":SetSpellByID(spellID [, isPet, showSubtext])", 2)
            end
            __classicapi_spell_tooltip(self, math.floor(id), isPet and true or false, showSubtext and true or false)
        end
        -- SetHyperlink(link): a full chat link or its payload; besides 1.12's item: and enchant:
        -- it shows spell: (SetSpellByID, with the rank), enchant: of a trade-skill recipe (the
        -- same spell tooltip, as tooltip/Hyperlink.cpp does: the engine's enchant: takes only
        -- Enchanting's craft spells) and quest: (title, then objectives, off the quest cache, which
        -- a miss asks for). Any other type raises "Unknown link type".
        local stock_link = methods.SetHyperlink
        if type(stock_link) == "function" then
            methods.SetHyperlink = function(self, link)
                if type(link) == "string" then
                    local _, _, payload = string.find(link, "|H(.-)|h")
                    link = payload or link
                    local _, _, spell = string.find(link, "^spell:(%-?%d+)")
                    if spell then
                        spell = tonumber(spell)
                        if spell < 0 then spell = 0 end
                        return __classicapi_spell_tooltip(self, spell, false, true)
                    end
                    local _, _, enchant = string.find(link, "^[Ee][Nn][Cc][Hh][Aa][Nn][Tt]:(%-?%d+)")
                    if enchant and __classicapi_is_trade_spell(tonumber(enchant)) then
                        return __classicapi_spell_tooltip(self, tonumber(enchant), false, true)
                    end
                    -- trade: opens the profession window and leaves the tooltip alone.
                    local _, _, trade = string.find(link, "^[Tt][Rr][Aa][Dd][Ee]:(.*)")
                    if trade then return __classicapi_open_trade_link(trade) end
                    local _, _, quest = string.find(link, "^quest:(%-?%d+)")
                    if quest then
                        self:ClearLines()
                        quest = math.max(tonumber(quest), 0)
                        local title, objectives = __classicapi_quest_text(quest)
                        if not title then __classicapi_quest_request(quest, false) end
                        if title then
                            self:AddLine(title, 1, 1, 1)
                            if objectives and objectives ~= "" then
                                self:AddLine(" ")
                                self:AddLine(objectives, 1, 0.82, 0, 1)
                            end
                            self:Show()
                        else
                            self:Hide()
                        end
                        return
                    end
                end
                return stock_link(self, link)
            end
        end
        local LINKS = {
            SetBagItem = function(b, s) return GetContainerItemLink(b, s) end,
            SetInventoryItem = function(u, s) return GetInventoryItemLink(u, s) end,
            SetLootItem = function(i) return GetLootSlotLink(i) end,
            SetLootRollItem = function(i) return GetLootRollItemLink and GetLootRollItemLink(i) end,
            SetMerchantItem = function(i) return GetMerchantItemLink(i) end,
            SetQuestItem = function(t, i) return GetQuestItemLink(t, i) end,
            SetQuestLogItem = function(t, i) return GetQuestLogItemLink(t, i) end,
            SetTradeSkillItem = function(s, r)
                if r then return GetTradeSkillReagentItemLink(s, r) end
                return GetTradeSkillItemLink(s)
            end,
            SetCraftItem = function(s, r)
                if r then return GetCraftReagentItemLink(s, r) end
                return GetCraftItemLink(s)
            end,
            SetAuctionItem = function(t, i) return GetAuctionItemLink(t, i) end,
            SetTradePlayerItem = function(i) return GetTradePlayerItemLink(i) end,
            SetTradeTargetItem = function(i) return GetTradeTargetItemLink(i) end,
            SetHyperlink = function(link)
                if type(link) ~= "string" then return nil end
                if string.find(link, "|H") then return link end
                local _, _, id = string.find(link, "^item:(%d+)")
                if id then
                    local name, _, quality = GetItemInfo(tonumber(id))
                    if name then
                        local _, _, _, hex = GetItemQualityColor(quality or 1)
                        return (hex or "|cffffffff") .. "|H" .. link .. "|h[" .. name .. "]|h|r"
                    end
                    -- not cached yet: still an item, with its id
                    return "|H" .. link .. "|h[]|h"
                end
                return nil
            end,
        }
        local function name_of(link)
            if not link then return nil end
            local _, _, n = string.find(link, "%[(.-)%]")
            return n
        end
        -- Recorded after the setter, which clears the tooltip through ClearLines; the setter's own
        -- return values pass through, however many it gives.
        local function record_item(self, link, ...)
            self.__classicapi_item = link
            self.__classicapi_unit, self.__classicapi_guid = nil, nil
            return ...
        end
        for setter_name, linker_fn in pairs(LINKS) do
            -- 5.0's loop variables are one pair for the whole loop: copy them for the closure
            local linker = linker_fn
            local orig = methods[setter_name]
            if type(orig) == "function" then
                methods[setter_name] = function(self, a, b, c, d)
                    local ok2, link = pcall(linker, a, b, c, d)
                    return record_item(self, ok2 and link or nil, orig(self, a, b, c, d))
                end
            end
        end
        local orig_unit = methods.SetUnit
        if type(orig_unit) == "function" then
            local function record_unit(self, unit, ...)
                self.__classicapi_unit = unit
                self.__classicapi_guid = UnitGUID and UnitGUID(unit) or nil
                self.__classicapi_item = nil
                return ...
            end
            methods.SetUnit = function(self, unit, a, b)
                return record_unit(self, unit, orig_unit(self, unit, a, b))
            end
        end
        local orig_clear = methods.ClearLines
        if type(orig_clear) == "function" then
            methods.ClearLines = function(self)
                self.__classicapi_item, self.__classicapi_unit, self.__classicapi_guid = nil, nil, nil
                return orig_clear(self)
            end
        end
        methods.GetItem = function(self)
            local link = self.__classicapi_item
            local id
            if link then
                local _, _, digits = string.find(link, "item:(%d+)")
                id = tonumber(digits)
            end
            return name_of(link), link, id
        end
        -- GetSpell() -> name, rank, spellID of the spell the tooltip shows; nothing with none.
        methods.GetSpell = function(self)
            local id = __classicapi_tip_spell(self)
            if not id then return end
            local name = C_Spell.GetSpellName(id)
            if not name then return end
            return name, C_Spell.GetSpellSubtext(id) or "", id
        end
        methods.HasItem = function(self) return self.__classicapi_item ~= nil end
        methods.HasSpell = function(self)
            local _, _, id = self:GetSpell()
            return id ~= nil
        end
        methods.HasUnit = function(self) return self.__classicapi_unit ~= nil end
        -- SetUnitAura(unit, index, filter) and the by-instance-ID forms, over SetUnitBuff /
        -- SetUnitDebuff. An instance ID is the aura's slot + 1: buffs 1-32, debuffs 33-48.
        methods.SetUnitAura = methods.SetUnitAura or function(self, unit, index, filter)
            if type(filter) == "string" and string.find(string.upper(filter), "HARMFUL", 1, true) then
                return self:SetUnitDebuff(unit, index)
            end
            return self:SetUnitBuff(unit, index)
        end
        local function by_instance(self, unit, id, harmful)
            local filter = harmful and "HARMFUL" or "HELPFUL"
            for i = 1, 40 do
                local aura = C_UnitAuras.GetAuraDataByIndex(unit, i, filter)
                if not aura then return end
                if aura.auraInstanceID == id then
                    if harmful then return self:SetUnitDebuff(unit, i) end
                    return self:SetUnitBuff(unit, i)
                end
            end
        end
        methods.SetUnitAuraByAuraInstanceID = function(self, unit, id)
            return by_instance(self, unit, id, (tonumber(id) or 0) > 32)
        end
        methods.SetUnitBuffByAuraInstanceID = function(self, unit, id) return by_instance(self, unit, id, false) end
        methods.SetUnitDebuffByAuraInstanceID = function(self, unit, id) return by_instance(self, unit, id, true) end
        methods.GetUnit = function(self)
            local unit = self.__classicapi_unit
            if not unit then return nil end
            return UnitName(unit), unit
        end
        -- GetUnitGUID() -> name, guid (unit/Tooltip.cpp): the unit the tooltip shows by the guid
        -- it had when set, which outlives a token like "mouseover"; nothing with no unit.
        -- SetFrameStack([showHidden [, showRegions [, highlightIndexChanged]]]) -> highlightFrame
        -- (tooltip/FrameStack.cpp, 4.3.4's CGTooltip::SetFrameStack): every frame under the
        -- cursor by strata then level, top first, the highlighted one's anchors after the list.
        -- Deviation: no SOURCE lines (the DLL records where each frame was created).
        local STRATA = { WORLD = 0, BACKGROUND = 1, LOW = 2, MEDIUM = 3, HIGH = 4, DIALOG = 5,
            FULLSCREEN = 6, FULLSCREEN_DIALOG = 7, TOOLTIP = 8 }
        local STRATA_NAME = {}
        for k, v in pairs(STRATA) do STRATA_NAME[v] = k end
        -- 4.3.4's colors, two of each so neighbouring levels alternate.
        local MOUSE = { { 1, 0.6, 0.4 }, { 0.867, 0.867, 0.533 } }
        local PLAIN = { { 0.4, 0.6, 1 }, { 0.533, 0.867, 0.867 } }
        local HIDDEN = { { 0.4, 0.4, 0.4 }, { 0.6, 0.6, 0.6 } }
        local REGION = { 0.533, 0.867, 0.867 }
        local highlightIndex = 0
        local function display_name(o)
            local name = o.GetName and o:GetName()
            if not name or name == "" then return tostring(o) end
            if getglobal(name) == o then return name end
            return tostring(o) .. " (" .. name .. ")"
        end
        local function under(o, x, y)
            local l, r, t, b = o:GetLeft(), o:GetRight(), o:GetTop(), o:GetBottom()
            if not (l and r and t and b) then return false end
            local s = o.GetEffectiveScale and o:GetEffectiveScale() or 1
            return x >= l * s and x <= r * s and y <= t * s and y >= b * s
        end
        methods.SetFrameStack = function(self, showHidden, showRegions, delta)
            self:ClearLines()
            local x, y = GetCursorPosition()
            local frames = {}
            local f = EnumerateFrames()
            while f do
                local visible = f:IsVisible() and true or false
                if (visible or showHidden) and under(f, x, y) then
                    table.insert(frames, { object = f, name = display_name(f),
                        strata = STRATA[f:GetFrameStrata() or ""] or 0, level = f:GetFrameLevel() or 0,
                        mouse = f:IsMouseEnabled() and true or false, visible = visible })
                end
                f = EnumerateFrames(f)
            end
            table.sort(frames, function(a, b)
                if a.strata ~= b.strata then return a.strata > b.strata end
                if a.level ~= b.level then return a.level > b.level end
                return string.lower(a.name) < string.lower(b.name)
            end)
            local list = {}
            for _, e in ipairs(frames) do
                table.insert(list, e)
                if showRegions then
                    local regions = { e.object:GetRegions() }
                    for _, r in ipairs(regions) do
                        local visible = r:IsVisible() and true or false
                        if (visible or showHidden) and under(r, x, y) then
                            table.insert(list, { object = r, name = display_name(r), strata = e.strata,
                                level = e.level, region = true, visible = visible })
                        end
                    end
                end
            end
            local count = table.getn(list)
            local at
            if count > 0 then
                highlightIndex = math.mod(math.mod(highlightIndex + (tonumber(delta) or 0), count) + count, count)
                at = highlightIndex + 1
            end
            local t, h = HIGHLIGHT_FONT_COLOR, NORMAL_FONT_COLOR
            self:AddDoubleLine(DEBUG_FRAMESTACK or "Frame Stack", string.format("(%.2f, %.2f)", x, y),
                t.r, t.g, t.b, h.r, h.g, h.b)
            local toggle, lastStrata, lastLevel, hcolor = 2, 9, 0, nil
            for i, e in ipairs(list) do
                if not e.region then
                    if e.strata ~= lastStrata then
                        self:AddLine(STRATA_NAME[e.strata] or "UNKNOWN", t.r, t.g, t.b)
                        lastLevel, lastStrata, toggle = e.level, e.strata, 1
                    end
                    if e.level ~= lastLevel then
                        toggle = math.mod(toggle, 2) + 1
                        lastLevel = e.level
                    end
                end
                local c = (not e.visible and HIDDEN[toggle]) or (e.region and REGION)
                    or (e.mouse and MOUSE[toggle]) or PLAIN[toggle]
                self:AddLine(string.format("%s<%d> %s%s", i == at and "-->" or "   ", e.level,
                    e.region and "   " or "", e.name), c[1], c[2], c[3])
                if i == at then hcolor = c end
            end
            local hl = at and list[at].object
            if hl then
                local n = 0
                for slot = 1, 5 do
                    local point, rel, relPoint, ox, oy = hl:GetPoint(slot)
                    if point then
                        n = n + 1
                        if n == 1 then self:AddLine("ANCHORS", t.r, t.g, t.b) end
                        local line
                        if rel and rel ~= UIParent:GetParent() then
                            line = string.format("   <%d> %s %s %s %.2f %.2f", n, point,
                                display_name(rel), relPoint or point, ox or 0, oy or 0)
                        else
                            line = string.format("   <%d> %s %.2f %.2f", n, point, ox or 0, oy or 0)
                        end
                        self:AddLine(line, hcolor[1], hcolor[2], hcolor[3])
                    end
                end
            end
            local handler = __classicapi_tooltip_script(self, "OnTooltipSetFrameStack")
            if type(handler) == "function" then
                local saved, saved1 = this, arg1
                this, arg1 = self, hl
                local ok, err = pcall(handler, self, hl)
                this, arg1 = saved, saved1
                if not ok and geterrorhandler then geterrorhandler()(err) end
            end
            self:Show()
            return hl
        end
        methods.GetUnitGUID = function(self)
            local guid = self.__classicapi_guid
            if not guid then return end
            local unit = self.__classicapi_unit
            if not (unit and UnitGUID(unit) == guid) then
                unit = UnitTokenFromGUID and UnitTokenFromGUID(guid)
            end
            return (unit and UnitName(unit)) or UNKNOWNOBJECT or "Unknown", guid
        end
    end
    if ok and tt and tt.Hide then tt:Hide() end
end

-- ScrollingMessageFrame: the later clients' scroll-by-lines calls, over 1.12's ScrollUp /
-- ScrollDown. A positive amount scrolls up, toward older lines, as the mouse wheel does.
do
    local probe = CreateFrame("ScrollingMessageFrame")
    probe:Hide()
    local m = getmetatable(probe).__index
    if m.ScrollUp and not m.ScrollByAmount then
        m.ScrollByAmount = function(self, amount)
            amount = math.floor((tonumber(amount) or 0) + 0.5)
            if amount > 0 then
                for _ = 1, amount do if self:AtTop() then break end; self:ScrollUp() end
            elseif amount < 0 then
                for _ = 1, -amount do if self:AtBottom() then break end; self:ScrollDown() end
            end
        end
        m.GetMaxScrollRange = m.GetMaxScrollRange or function(self)
            local n = self.GetNumMessages and self:GetNumMessages() or 0
            local shown = self.GetNumLinesDisplayed and self:GetNumLinesDisplayed() or 0
            return math.max(0, n - shown)
        end
        m.GetScrollOffset = m.GetScrollOffset or function(self) return self:GetCurrentScroll() end
        m.SetScrollOffset = m.SetScrollOffset or function(self, offset)
            self:ScrollToBottom()
            self:ScrollByAmount(tonumber(offset) or 0)
        end
    end
end
