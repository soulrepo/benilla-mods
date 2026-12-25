-- Ported from grom's benilla-octo (MIT OR Apache-2.0), classic_api/lua/widgets_flags.lua.
-- Setter and getter pairs. The ones with a `__classicapi_*` call are acted on by the core
-- (ui/widgets.rs); the rest are kept only: each getter answers what its setter was given, in the
-- shape the reference answers, and nothing drawn or delivered changes.
--
-- The chunk returns its installer. `W` holds the method tables by class name.
return function(W)
    local function kept()
        return setmetatable({}, { __mode = "k" })
    end

    local function label(self)
        return (self.GetName and self:GetName()) or "<unnamed>"
    end

    -- The client's flag read: an absent argument is `default`, false and 0 are off, the rest on.
    local function flag(value, default)
        if value == nil then return default end
        return not (value == false or value == 0)
    end

    -- A true/false pair. `strict` is Lua truth, for the setters that read their argument so.
    local function pair(m, getter, setter, initial, strict)
        local state = kept()
        m[setter] = function(self, value)
            if strict then
                state[self] = (value ~= nil and value ~= false)
            else
                state[self] = flag(value, false)
            end
        end
        m[getter] = function(self)
            local value = state[self]
            if value == nil then return initial end
            return value
        end
        return state
    end

    local function each(tables, install)
        for i = 1, table.getn(tables) do install(tables[i]) end
    end

    -- ── Frame ────────────────────────────────────────────────────────────────────────────────
    local m = W.Frame
    pair(m, "CanPropagateMouseClicks", "SetPropagateMouseClicks", false)
    -- Motion propagation is acted on: the core's hover walk passes it to the frames below.
    do
        local state = kept()
        m.SetPropagateMouseMotion = function(self, value)
            state[self] = flag(value, false)
            __classicapi_propagate_motion(self, state[self])
        end
        m.CanPropagateMouseMotion = function(self)
            local value = state[self]
            if value == nil then return false end
            return value
        end
    end
    pair(m, "IsUsingParentLevel", "SetUsingParentLevel", false)

    local unsaved = kept()
    function m.SetDontSavePosition(self, value)
        unsaved[self] = flag(value, true) or nil
    end
    function m.GetDontSavePosition(self)
        return unsaved[self] and 1 or nil
    end

    -- One gradient per end: index 0 is the left or top, 1 the right or bottom.
    local gradients = kept()
    function m.SetAlphaGradient(self, index, gradient)
        if (index ~= 0 and index ~= 1) or type(gradient) ~= "table"
            or type(gradient.x) ~= "number" or type(gradient.y) ~= "number" then
            error("Usage: " .. label(self) .. ":SetAlphaGradient(index, gradient)", 2)
        end
        local ends = gradients[self]
        if not ends then
            ends = {}
            gradients[self] = ends
        end
        ends[index] = { x = gradient.x, y = gradient.y }
        local a, b = ends[0], ends[1]
        __classicapi_alpha_gradient(self, a and a.x or 0, a and a.y or 0, b and b.x or 0, b and b.y or 0)
    end
    function m.ClearAlphaGradient(self)
        gradients[self] = nil
        __classicapi_alpha_gradient(self)
    end
    function m.HasAlphaGradient(self)
        return gradients[self] ~= nil
    end

    -- What a clipping frame's children and regions draw, and where the mouse finds them, is cut to
    -- its rect (frame/ClipChildren.cpp).
    local clips = kept()
    function m.SetClipsChildren(self, value)
        if value == nil then error("Usage: self:SetClipsChildren(clipsChildren)", 2) end
        clips[self] = value ~= false or nil
        __classicapi_clips_children(self, clips[self] or false)
    end
    function m.DoesClipChildren(self)
        return clips[self] or false
    end

    -- The click and the motion half of the mouse (frame/MouseInput.cpp). A press goes to the top
    -- frame that takes clicks and does not let the button through.
    local function halves(self, click, motion)
        local on = click or motion
        local c, m = __classicapi_mouse_halves(self)
        if on ~= (c or m) then self:EnableMouse(on) end
        __classicapi_set_mouse_halves(self, click, motion)
    end
    function m.SetMouseClickEnabled(self, value)
        local _, motion = __classicapi_mouse_halves(self)
        halves(self, flag(value, false), motion)
    end
    function m.SetMouseMotionEnabled(self, value)
        halves(self, __classicapi_mouse_halves(self), flag(value, false))
    end
    function m.IsMouseClickEnabled(self)
        local click = __classicapi_mouse_halves(self)
        return click
    end
    function m.IsMouseMotionEnabled(self)
        local _, motion = __classicapi_mouse_halves(self)
        return motion
    end
    -- EnableMouseMotion([enable]): the motion half under its other name.
    m.EnableMouseMotion = function(self, value) self:SetMouseMotionEnabled(value) end
    local BUTTONS = { leftbutton = "LeftButton", rightbutton = "RightButton",
        middlebutton = "MiddleButton", button4 = "Button4", button5 = "Button5" }
    function m.SetPassThroughButtons(self, ...)
        local names = {}
        for i = 1, arg.n do
            if type(arg[i]) ~= "string" then
                error("Usage: self:SetPassThroughButtons([button1, ...])", 2)
            end
            local name = BUTTONS[string.lower(arg[i])]
            if name then table.insert(names, name) end
        end
        __classicapi_pass_buttons(self, names)
    end

    local insets = kept()
    function m.SetClampRectInsets(self, left, right, top, bottom)
        if type(left) ~= "number" or type(right) ~= "number"
            or type(top) ~= "number" or type(bottom) ~= "number" then
            error("Usage: " .. label(self) .. ":SetClampRectInsets(left, right, top, bottom)", 2)
        end
        insets[self] = { left, right, top, bottom }
        __classicapi_clamp_insets(self, left, right, top, bottom)
    end
    function m.GetClampRectInsets(self)
        local set = insets[self]
        if not set then return 0, 0, 0, 0 end
        return set[1], set[2], set[3], set[4]
    end

    -- ── Button ───────────────────────────────────────────────────────────────────────────────
    each({ W.Button, W.CheckButton, W.LootButton }, function(b)
        pair(b, "GetMotionScriptsWhileDisabled", "SetMotionScriptsWhileDisabled", false)
    end)

    -- ── Model ────────────────────────────────────────────────────────────────────────────────
    each({ W.Model, W.PlayerModel, W.DressUpModel, W.TabardModel }, function(model)
        pair(model, "GetDoBlend", "SetDoBlend", false, true)
        pair(model, "GetKeepModelOnHide", "SetKeepModelOnHide", false, true)
    end)

    local dress = W.DressUpModel
    pair(dress, "GetAutoDress", "SetAutoDress", true, true)
    local sheathed = kept()
    function dress.SetSheathed(self, value, hideWeapons)
        sheathed[self] = (value ~= nil and value ~= false)
    end
    function dress.GetSheathed(self)
        return sheathed[self] or false
    end

    -- ── EditBox ──────────────────────────────────────────────────────────────────────────────
    pair(W.EditBox, "IsCountInvisibleLetters", "SetCountInvisibleLetters", false, true)

    -- ── FontString ───────────────────────────────────────────────────────────────────────────
    local lines = kept()
    function W.FontString.SetMaxLines(self, count)
        count = tonumber(count)
        lines[self] = count and count >= 1 and math.floor(count) or nil
        __classicapi_max_lines(self, lines[self] or 0)
    end
    function W.FontString.GetMaxLines(self)
        return lines[self] or 0
    end

    -- ── StatusBar ────────────────────────────────────────────────────────────────────────────
    local bar = W.StatusBar
    local reversed = kept()
    function bar.SetReverseFill(self, value)
        reversed[self] = flag(value, false)
        __classicapi_bar_mode(self, "reverse", reversed[self] and 1 or 0)
    end
    function bar.GetReverseFill(self) return reversed[self] or false end
    local rotates = kept()
    function bar.SetRotatesTexture(self, value)
        rotates[self] = flag(value, false)
        __classicapi_bar_mode(self, "rotates", rotates[self] and 1 or 0)
    end
    function bar.GetRotatesTexture(self) return rotates[self] or false end

    local STYLES = { STANDARD = 0, STANDARD_NO_RANGE_FILL = 1, CENTER = 2, REVERSE = 3 }
    local styles = kept()
    function bar.SetFillStyle(self, style)
        local id
        if type(style) == "number" then
            if style == 0 or style == 1 or style == 2 or style == 3 then id = style end
        elseif type(style) == "string" then
            id = STYLES[string.upper(style)]
        end
        if not id then
            error("Usage: " .. label(self) .. ":SetFillStyle(fillStyle)", 2)
        end
        styles[self] = id
        __classicapi_bar_mode(self, "style", id)
    end
    function bar.GetFillStyle(self)
        return styles[self] or 0
    end

    -- ── Texture ──────────────────────────────────────────────────────────────────────────────
    local tex = W.Texture
    local offsets = kept()
    local function corner(index)
        return index == 1 or index == 2 or index == 3 or index == 4
    end
    function tex.SetVertexOffset(self, vertexIndex, offsetX, offsetY)
        if not corner(vertexIndex) then
            error("Usage: " .. label(self) .. ":SetVertexOffset(vertexIndex, offsetX, offsetY)", 2)
        end
        local set = offsets[self]
        if not set then
            set = {}
            offsets[self] = set
        end
        set[vertexIndex] = {
            type(offsetX) == "number" and offsetX or 0,
            type(offsetY) == "number" and offsetY or 0,
        }
        local flat = {}
        for i = 1, 4 do
            local at = set[i]
            flat[i * 2 - 1], flat[i * 2] = at and at[1] or 0, at and at[2] or 0
        end
        __classicapi_vertex_offsets(self, flat)
    end
    function tex.GetVertexOffset(self, vertexIndex)
        if not corner(vertexIndex) then
            error("Usage: " .. label(self) .. ":GetVertexOffset(vertexIndex)", 2)
        end
        local at = offsets[self] and offsets[self][vertexIndex]
        if not at then return 0, 0 end
        return at[1], at[2]
    end

    -- ── The constants those setters are called with ──────────────────────────────────────────
    UPPER_LEFT_VERTEX, LOWER_LEFT_VERTEX, UPPER_RIGHT_VERTEX, LOWER_RIGHT_VERTEX = 1, 2, 3, 4
    Enum = Enum or {}
    Enum.StatusBarFillStyle = { Standard = 0, StandardNoRangeFill = 1, Center = 2, Reverse = 3 }
end
