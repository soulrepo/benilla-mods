-- Ported from grom's benilla-octo (MIT OR Apache-2.0), classic_api/lua/widgets_cooldown.lua.
-- The Cooldown frame type: a Frame that counts one cooldown down, shows its time left as a
-- shade and as numbers, runs `OnCooldownDone` when it ends and hides itself after the flash.
--
-- What is drawn, after ClassicAPI's frame/Cooldown.cpp: the swipe, a fan over what is left; the
-- edge, a line that turns with it; and the flash at the end. The countdown numbers are a real
-- font string.
--
-- A cooldown that is running has a child frame with an `OnUpdate`; one that is idle, paused or
-- hidden has none, so a cooldown costs nothing until it is started.
--
-- The chunk returns its installer; see `widgets_intrinsic.lua` for `W.types`.
return function(W)
    local type, tonumber, floor, ceil, format = type, tonumber, math.floor, math.ceil, string.format
    local frameType, frameIsType = W.Frame.GetObjectType, W.Frame.IsObjectType

    -- The CVar that turns the numbers on is registered when the first cooldown is made, so a
    -- session without one registers nothing.
    local registered = false

    local state = setmetatable({}, { __mode = "k" })

    local function label(self)
        return (self.GetName and self:GetName()) or "<unnamed>"
    end

    local function num(v)
        local t = type(v)
        if t == "number" then return v end
        if t == "string" then return tonumber(v) end
    end

    local function flag(v)
        return (v and v ~= 0) and true or false
    end

    -- The `countdownForCooldowns` CVar, read at most once a second for all cooldowns together.
    local numbersOn, numbersReadAt = false, nil
    local function numbersWanted(now)
        if not numbersReadAt or now - numbersReadAt >= 1 or now < numbersReadAt then
            local ok, value = pcall(GetCVar, "countdownForCooldowns")
            numbersOn = ok and tonumber(value) == 1
            numbersReadAt = now
        end
        return numbersOn
    end

    -- The phase at `now`, with nothing changed: "sweep", "flash" or nil for a cooldown that is
    -- over or was never started.
    local function phaseAt(s, now)
        if not s.start then return nil end
        local finish = s.start + s.duration
        if not s.done and now < finish then return "sweep" end
        if s.drawBling and now < finish + s.modRate then return "flash" end
        return nil
    end

    local function clock(s)
        return s.paused and s.pausedAt or GetTime()
    end

    local function countdownBucket(s, left)
        if left < s.millisecondsThreshold then
            return -1 - ceil(left * 10)
        end
        local seconds = ceil(left)
        if seconds < 60 then return seconds end
        if seconds < 3600 then
            if seconds < s.abbrevThreshold then return seconds end
            return 100000 + ceil(seconds / 60)
        end
        if seconds < 86400 then return 200000 + ceil(seconds / 3600) end
        return 300000 + ceil(seconds / 86400)
    end

    local function countdownText(s, left)
        if s.formatter then
            local ok, text = pcall(s.formatter.FormatNumber, s.formatter, left)
            return ok and text or ""
        end
        if left < s.millisecondsThreshold then
            return format("%.1f", ceil(left * 10) / 10)
        end
        local seconds = ceil(left)
        if seconds < 60 then return format("%d", seconds) end
        if seconds < 3600 then
            if seconds < s.abbrevThreshold then
                return format("%d:%02d", floor(seconds / 60), seconds - floor(seconds / 60) * 60)
            end
            return format("%dm", ceil(seconds / 60))
        end
        if seconds < 86400 then return format("%dh", ceil(seconds / 3600)) end
        return format("%dd", ceil(seconds / 86400))
    end

    local function countdownString(self, s)
        if not s.text then
            local text = self:CreateFontString(nil, "OVERLAY")
            text:SetFont("Fonts\\FRIZQT__.TTF", 16, "OUTLINE")
            text:SetPoint("CENTER", self, "CENTER", 0, -1)
            s.text = text
        end
        return s.text
    end

    -- The flash's seven keys, a sixth of its time apart.
    local FLASH_SCALE = { 1, 0.6993007, 0.5405405, 0.6289308, 0.7518797, 0.625, 0.8695652 }
    local FLASH_ALPHA = { 0, 0.5, 1, 0.75, 0.5, 0.25, 0 }
    local FLASH_TURN = { 0, -0.1303761, -0.25918141, -0.39269909, -0.51836282, -0.6518805, -0.78539819 }
    local LAYERS = { swipe = "ARTWORK", edge = "OVERLAY", bling = "ARTWORK" }
    local FILES = { swipe = "Interface\\Cooldown\\star4", edge = "Interface\\Cooldown\\edge",
        bling = "Interface\\Cooldown\\star4" }

    -- One of the three textures, made when it is first drawn. No file is a solid colour.
    local function part(self, s, slot)
        local t = s.parts[slot]
        if not t then
            t = self:CreateTexture(nil, LAYERS[slot])
            t:SetAllPoints(self)
            t:Hide()
            s.parts[slot] = t
            s.stale[slot] = true
            if slot == "bling" then t:SetBlendMode("ADD") end
        end
        if s.stale[slot] then
            s.stale[slot] = nil
            local file, c = s[slot .. "Texture"] or FILES[slot], s[slot .. "Color"]
            if file == "" then
                t:SetTexture(1, 1, 1, 1)
            else
                t:SetTexture(file)
            end
            t:SetVertexColor(c[1], c[2], c[3], c[4])
        end
        return t
    end
    local function hidePart(s, slot)
        local t = s.parts[slot]
        if t then t:Hide() end
    end

    -- RotateQuadTexCoords, in SetTexCoord's order: upper left, lower left, upper right, lower right.
    local function turnCoords(t, angle, scale)
        local c, n = math.cos(angle) * 0.5 * scale, math.sin(angle) * 0.5 * scale
        t:SetTexCoord(0.5 - c + n, 0.5 - n - c, 0.5 - c - n, 0.5 - n + c,
            0.5 + c + n, 0.5 + n - c, 0.5 + c - n, 0.5 + n + c)
    end

    local function edgeFactor(self, s)
        return s.edgeFactor or self:GetEffectiveScale()
    end

    -- Put the pieces and the numbers where `now` has them. Each is written only when what it shows
    -- changes: the sweep by half units of the frame's outline, the numbers by their text.
    local function draw(self, s, now, phase)
        if phase == "sweep" then
            local done = (now - s.start) / s.duration
            if done < 0 then done = 0 elseif done > 1 then done = 1 end
            local steps = 4 * ((self:GetWidth() or 0) + (self:GetHeight() or 0))
            if steps < 1 then steps = 1 end
            local at = floor(done * steps)
            if at ~= s.shownAt or s.moved then
                s.shownAt, s.moved = at, false
                hidePart(s, "bling")
                if s.drawSwipe then
                    local t, from = part(self, s, "swipe"), s.rotation / (2 * math.pi)
                    if s.reverse then
                        __classicapi_sweep(t, from, from + done)
                    else
                        __classicapi_sweep(t, from + done, from + 1)
                    end
                    t:Show()
                else
                    hidePart(s, "swipe")
                end
                if s.drawEdge then
                    local t = part(self, s, "edge")
                    turnCoords(t, done * -2 * math.pi - s.rotation, edgeFactor(self, s))
                    t:Show()
                else
                    hidePart(s, "edge")
                end
            end
        elseif phase == "flash" then
            s.shownAt = nil
            hidePart(s, "edge")
            -- A reverse frame stays covered under its flash.
            if s.reverse and s.drawSwipe then
                local t, from = part(self, s, "swipe"), s.rotation / (2 * math.pi)
                __classicapi_sweep(t, from, from + 1)
                t:Show()
            else
                hidePart(s, "swipe")
            end
            local at = (now - s.start - s.duration) / s.modRate * 6
            if at < 0 then at = 0 elseif at > 6 then at = 6 end
            local k = at < 5 and floor(at) or 5
            local function key(of) return of[k + 1] + (of[k + 2] - of[k + 1]) * (at - k) end
            local t, c = part(self, s, "bling"), s.blingColor
            turnCoords(t, key(FLASH_TURN), key(FLASH_SCALE))
            t:SetVertexColor(c[1], c[2], c[3], c[4] * key(FLASH_ALPHA))
            t:Show()
        else
            s.shownAt = nil
            for slot in pairs(s.parts) do hidePart(s, slot) end
        end

        local wantNumbers = phase == "sweep" and not s.hideNumbers
            and s.duration * 1000 > s.minimumDuration
            and numbersWanted(s.paused and GetTime() or now)
        if wantNumbers then
            local left = s.start + s.duration - now
            if not s.formatter then
                local bucket = countdownBucket(s, left)
                if bucket ~= s.textBucket then
                    s.textBucket = bucket
                    local text = countdownText(s, left)
                    if text ~= s.shownText then
                        s.shownText = text
                        if text ~= "" or s.text then countdownString(self, s):SetText(text) end
                    end
                end
            else
                s.textBucket = nil
                local text = countdownText(s, left)
                if text ~= s.shownText then
                    s.shownText = text
                    if text ~= "" or s.text then countdownString(self, s):SetText(text) end
                end
            end
        elseif s.shownText ~= "" then
            s.textBucket = nil
            s.shownText = ""
            if s.text then countdownString(self, s):SetText("") end
        end
    end

    local function rest(s)
        if s.driving then
            s.driving = false
            s.driver:SetScript("OnUpdate", nil)
        end
    end

    -- One step of a running cooldown: the end of the sweep runs the script once, and the end of
    -- the flash hides the frame.
    local function step(self, s)
        local now = clock(s)
        if s.start and not s.done and now >= s.start + s.duration then
            s.done = true
            W.fire(self, "OnCooldownDone")
            if state[self] ~= s or not s.start then return end
        end
        local phase = phaseAt(s, now)
        draw(self, s, now, phase)
        if not phase then
            rest(s)
            self:Hide()
        end
    end

    local function drive(self, s)
        if s.paused then
            rest(s)
            return
        end
        if s.driving then return end
        if not s.driver then
            s.driver = CreateFrame("Frame", nil, self)
            s.tick = function() step(self, s) end
        end
        s.driving = true
        s.driver:SetScript("OnUpdate", s.tick)
    end

    local function begin(self, s, start, duration, modRate)
        if duration <= 0 then
            s.start, s.duration, s.done = nil, 0, true
            rest(s)
            draw(self, s, 0, nil)
            self:Hide()
            return
        end
        s.start, s.duration, s.done = start, duration, false
        s.modRate = (modRate and modRate > 0) and modRate or 1
        s.edgeLive = s.drawEdge
        if s.paused then s.pausedAt = GetTime() end
        self:Show()
        local now = clock(s)
        draw(self, s, now, phaseAt(s, now))
        drive(self, s)
    end

    local C = {}

    function C.GetObjectType() return "Cooldown" end
    function C.IsObjectType(self, name)
        if type(name) == "string" and string.lower(name) == "cooldown" then return 1 end
        return frameIsType(self, name)
    end

    function C.SetCooldown(self, start, duration, modRate)
        start, duration = num(start), num(duration)
        if not start or not duration then
            error("Usage: " .. label(self) .. ":SetCooldown(start, duration[, modRate])", 2)
        end
        begin(self, state[self], start, duration, num(modRate))
    end

    function C.SetCooldownDuration(self, duration, modRate)
        duration = num(duration)
        if not duration then
            error("Usage: " .. label(self) .. ":SetCooldownDuration(duration[, modRate])", 2)
        end
        begin(self, state[self], GetTime(), duration, num(modRate))
    end

    function C.SetCooldownFromExpirationTime(self, expirationTime, duration, modRate)
        expirationTime, duration = num(expirationTime), num(duration)
        if not expirationTime or not duration then
            error("Usage: " .. label(self)
                .. ":SetCooldownFromExpirationTime(expirationTime, duration[, modRate])", 2)
        end
        begin(self, state[self], expirationTime - duration, duration, num(modRate))
    end

    function C.Clear(self)
        local s = state[self]
        s.start, s.duration, s.done = nil, 0, true
        rest(s)
        draw(self, s, 0, nil)
        self:Hide()
    end

    function C.GetCooldownTimes(self)
        local s = state[self]
        if not s.start then return 0, 0 end
        if phaseAt(s, clock(s)) == "sweep" then
            return s.start * 1000, s.duration * 1000
        end
        return (s.start + s.duration) * 1000, 1000 * s.modRate
    end

    function C.GetCooldownDuration(self)
        local _, duration = self:GetCooldownTimes()
        return duration
    end

    function C.GetCooldownDisplayDuration(self)
        local _, duration = self:GetCooldownTimes()
        return duration / state[self].modRate
    end

    function C.SetPaused(self, paused)
        local s = state[self]
        paused = flag(paused)
        if paused == s.paused then return end
        if paused then
            s.paused, s.pausedAt = true, GetTime()
            rest(s)
        else
            -- The time spent paused is time the cooldown did not run.
            if s.start then s.start = s.start + (GetTime() - s.pausedAt) end
            s.paused, s.pausedAt = false, nil
            if s.start and phaseAt(s, GetTime()) then drive(self, s) end
        end
    end
    function C.Pause(self) self:SetPaused(true) end
    function C.Resume(self) self:SetPaused(false) end
    function C.IsPaused(self) return state[self].paused end

    local function pair(name, field)
        C["Set" .. name] = function(self, value)
            state[self][field] = flag(value)
            state[self].moved = true
        end
        C["Get" .. name] = function(self) return state[self][field] end
    end
    pair("Reverse", "reverse")
    pair("DrawEdge", "drawEdge")
    pair("DrawSwipe", "drawSwipe")
    pair("DrawBling", "drawBling")
    pair("HideCountdownNumbers", "hideNumbers")

    local function number(name, field, argument)
        C["Set" .. name] = function(self, value)
            value = num(value)
            if not value then
                error("Usage: " .. label(self) .. ":Set" .. name .. "(" .. argument .. ")", 2)
            end
            state[self][field] = value
            state[self].textBucket = nil
            state[self].moved = true
        end
        C["Get" .. name] = function(self) return state[self][field] end
    end
    number("Rotation", "rotation", "radians")
    number("CountdownAbbrevThreshold", "abbrevThreshold", "seconds")
    number("CountdownMillisecondsThreshold", "millisecondsThreshold", "seconds")
    number("MinimumCountdownDuration", "minimumDuration", "milliseconds")

    local function colour(self, method, into, r, g, b, a)
        r, g, b = num(r), num(g), num(b)
        if not r or not g or not b then
            error("Usage: " .. label(self) .. ":" .. method .. "(r, g, b [, a])", 3)
        end
        into[1], into[2], into[3], into[4] = r, g, b, num(a) or 1
    end

    local function repaint(s, slot)
        s.stale[slot], s.moved = true, true
    end

    -- The edge's size against the frame, kept as the factor on its coordinates.
    function C.SetEdgeScale(self, scale)
        scale = num(scale)
        if not scale then error("Usage: " .. label(self) .. ":SetEdgeScale(scale)", 2) end
        local s = state[self]
        s.edgeFactor, s.moved = 1 / math.max(scale, 0.001), true
    end
    function C.GetEdgeScale(self)
        return 1 / math.max(edgeFactor(self, state[self]), 0.001)
    end
    function C.SetUseCircularEdge(self, on)
        local s = state[self]
        s.edgeFactor, s.moved = flag(on) and 1 or 0.70710677, true
    end

    function C.SetSwipeColor(self, r, g, b, a)
        local s = state[self]
        colour(self, "SetSwipeColor", s.swipeColor, r, g, b, a)
        repaint(s, "swipe")
    end
    function C.SetEdgeColor(self, r, g, b, a)
        colour(self, "SetEdgeColor", state[self].edgeColor, r, g, b, a)
        repaint(state[self], "edge")
    end

    local function texture(method, fileField, colourField, slot)
        C[method] = function(self, file, r, g, b, a)
            local s = state[self]
            if type(file) ~= "string" then
                error("Usage: " .. label(self) .. ":" .. method .. "(\"texture\" [, r, g, b, a])", 2)
            end
            s[fileField] = file
            if r ~= nil or g ~= nil or b ~= nil then
                colour(self, method, s[colourField], r, g, b, a)
            end
            repaint(s, slot)
        end
    end
    texture("SetSwipeTexture", "swipeTexture", "swipeColor", "swipe")
    texture("SetEdgeTexture", "edgeTexture", "edgeColor", "edge")
    texture("SetBlingTexture", "blingTexture", "blingColor", "bling")

    function C.GetCountdownFontString(self)
        return countdownString(self, state[self])
    end

    function C.SetCountdownFormatter(self, formatter)
        local s = state[self]
        if formatter ~= nil and not (pcall(function() return formatter.FormatNumber end)
            and formatter.FormatNumber) then
            error("Usage: " .. label(self) .. ":SetCountdownFormatter([formatter])", 2)
        end
        s.formatter = formatter
        s.shownText = nil
        s.textBucket = nil
    end
    function C.GetCountdownFormatter(self) return state[self].formatter end

    W.types.cooldown = {
        kind = "Frame",
        setup = function(frame)
            if not registered then
                registered = true
                __classicapi_register_cvar("countdownForCooldowns", "0")
            end
            -- A new cooldown is one whose sweep is already over: shown, it lasts out its flash.
            local s = {
                start = GetTime(), duration = 0, done = true, modRate = 1,
                paused = false, reverse = false, drawEdge = false, drawSwipe = true,
                drawBling = true, hideNumbers = false, rotation = 0,
                abbrevThreshold = 120, millisecondsThreshold = 0, minimumDuration = 2000,
                swipeColor = { 0, 0, 0, 160 / 255 }, edgeColor = { 1, 1, 1, 1 },
                blingColor = { 0.3, 0.6, 1, 1 },
                parts = {}, stale = {}, moved = true, shownText = "",
            }
            state[frame] = s
            for name, method in pairs(C) do frame[name] = method end
            drive(frame, s)
        end,
        templates = {
            cooldownframetemplate = function(frame)
                local parent = frame:GetParent()
                if parent then frame:SetAllPoints(parent) end
                frame:Hide()
            end,
        },
    }
end
