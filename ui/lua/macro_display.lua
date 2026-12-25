-- What a macro's action button shows (macro/ShowTooltip.cpp, IconPath.cpp, Display.cpp,
-- tooltip/SetAction.cpp, action/ItemState.cpp): the spell or item of its `#showtooltip` / `#show`
-- line, else of its first action line (3.3.5's rule), or what C_Macro.SetMacroDisplay published.
--   - the icon, only while the macro's own icon is the question mark (IconPath.cpp);
--   - the tooltip, only under `#showtooltip` or a published display (SetAction.cpp);
--   - cooldown, usable and range of that spell or item, and an item's count.
-- With SuperCleveRoidMacros loaded only published macros are shown, unless it set
-- CleveRoids.ClassicAPIMacroDisplay, which hands every macro to this display.
-- Deviation: the DLL writes the spell into the engine's per-macro cache and hooks the engine's
-- icon getter; here the action-bar globals answer for a macro slot, so the macro window grid and
-- the drag cursor keep the macro's own icon.

local M = __classicapi_macros
if not M then return end

local strfind, strlower = string.find, string.lower
local QUESTION = "inv_misc_questionmark"

-- Spell id -> spell book slot, rebuilt when the book changes.
local book
local function book_slot(id)
    if not book then
        book = {}
        local i = 1
        while GetSpellName(i, "spell") do
            local ok, sid = pcall(function() return select(10, GetSpellInfo(i, "spell")) end)
            if ok and type(sid) == "number" then book[sid] = i end
            i = i + 1
        end
    end
    return book[id]
end
local watch = CreateFrame("Frame")
watch:RegisterEvent("SPELLS_CHANGED")
watch:RegisterEvent("LEARNED_SPELL_IN_TAB")
watch:SetScript("OnEvent", function() book = nil end)

local function yielding()
    return IsAddOnLoaded and IsAddOnLoaded("SuperCleveRoidMacros")
        and not (CleveRoids and CleveRoids.ClassicAPIMacroDisplay)
end

-- slot -> { kind, id, tip, icon } or false, kept for one frame.
local cache, cachedAt = {}, nil
local function shown(slot)
    local now = GetTime()
    if now ~= cachedAt or M.dirty then cache, cachedAt, M.dirty = {}, now, false end
    local c = cache[slot]
    if c ~= nil then return c end
    c = false
    local name = GetActionText(slot)
    local index = name and GetMacroIndexByName(name)
    if index and index > 0 then
        local _, texture, body = GetMacroInfo(index)
        local published = M.published(index)
        if published or not yielding() then
            local ok, kind, id = pcall(M.shown, index, body or "")
            if ok and (kind == "spell" or kind == "item") and id then
                local tip = published
                if not tip then
                    for line in string.gfind((body or "") .. "\n", "([^\r\n]*)[\r\n]") do
                        local l = strlower(string.gsub(line, "^%s+", ""))
                        if strfind(l, "^#showtooltip") then tip = true break end
                        if strfind(l, "^#show") then break end
                    end
                end
                c = { kind = kind, id = id, tip = tip,
                    icon = strfind(strlower(texture or ""), QUESTION, 1, true) ~= nil }
            end
        end
    end
    cache[slot] = c
    return c
end

-- Repaint (ShowTooltip.cpp's ACTIONBAR_SLOT_CHANGED for each slot whose resolution changed),
-- read every 0.2 s, the cadence SecureStateDriver uses for the same evaluator.
local last, elapsed, top = {}, 0, 120
watch:SetScript("OnUpdate", function()
    elapsed = elapsed + (arg1 or 0)
    if elapsed < 0.2 then return end
    elapsed = 0
    top = math.max(top, __classicapi_top_slot())
    for slot = 1, top do
        local c = shown(slot)
        local key = c and (c.kind .. c.id .. (c.icon and "i" or "")) or false
        if last[slot] ~= nil and last[slot] ~= key then
            __classicapi_fire("ACTIONBAR_SLOT_CHANGED", slot)
        end
        last[slot] = key
    end
end)

local function wrap(name, f)
    local stock = getglobal(name)
    if type(stock) ~= "function" then return end
    setglobal(name, function(slot, a, b)
        local c = type(slot) == "number" and shown(slot)
        if c then
            local done, r1, r2, r3, r4 = f(c, slot, a, b)
            if done then return r1, r2, r3, r4 end
        end
        return stock(slot, a, b)
    end)
end

wrap("GetActionTexture", function(c)
    if not c.icon then return false end
    local tex
    if c.kind == "spell" then
        tex = C_Spell.GetSpellTexture(c.id)
    else
        tex = GetItemIcon and GetItemIcon(c.id)
    end
    if tex then return true, tex end
    return false
end)

wrap("GetActionCooldown", function(c)
    if c.kind == "spell" then
        local at = book_slot(c.id)
        if at then return true, GetSpellCooldown(at, "spell") end
        return false
    end
    if GetItemCooldown then return true, GetItemCooldown(c.id) end
    return false
end)

wrap("IsUsableAction", function(c)
    if c.kind == "spell" then
        if IsUsableSpell then return true, IsUsableSpell(c.id) end
        return false
    end
    if IsUsableItem then return true, IsUsableItem(c.id) end
    return false
end)

wrap("IsActionInRange", function(c, slot, unit)
    if c.kind == "spell" and IsSpellInRange then
        local ok, r = pcall(IsSpellInRange, c.id, unit or "target")
        if ok then
            if r == 1 then return true, 1 end
            if r == 0 then return true, 0 end
            return true, nil
        end
    end
    return false
end)

wrap("GetActionCount", function(c)
    if c.kind == "item" and GetItemCount then
        local _, _, _, _, _, _, stack = GetItemInfo(c.id)
        if (stack or 1) > 1 then return true, GetItemCount(c.id) end
    end
    return false
end)

-- GameTooltip:SetAction(slot): the shown spell's or item's tooltip under #showtooltip.
do
    local probe = CreateFrame("GameTooltip", "ClassicAPIMacroDisplayProbe")
    local methods = getmetatable(probe) and getmetatable(probe).__index
    if type(methods) == "table" and type(methods.SetAction) == "function" then
        local stock = methods.SetAction
        methods.SetAction = function(self, slot)
            local c = type(slot) == "number" and shown(slot)
            if c and c.tip then
                if c.kind == "spell" and self.SetSpellByID then
                    return self:SetSpellByID(c.id)
                elseif c.kind == "item" then
                    return self:SetHyperlink("item:" .. c.id .. ":0:0:0")
                end
            end
            return stock(self, slot)
        end
    end
end
