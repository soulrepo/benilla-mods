-- Ported from grom's benilla-octo (MIT OR Apache-2.0), classic_api/lua/animation.lua.
-- Animation groups: `CreateAnimationGroup` on frames, textures and font strings, the group and
-- animation objects under it, and the clock that advances them.
--
-- An `Alpha` animation writes its region's alpha, a `VertexColor` one its colour, a `FlipBook` and
-- a `TextureCoord` one its texture coordinates. `Translation`, `Scale`, `Rotation` and `Path` move
-- what the region, or everything below the frame, draws (`__classicapi_anim_pose`, ui/widgets.rs),
-- and never a rect a script or an anchor reads. Semantics after ClassicAPI's animation/*.cpp.
--
-- The clock is one frame with an `OnUpdate`, made on the first `Play` and holding the script
-- only while some group is playing. With nothing playing there is no handler and no cost.
--
-- The chunk returns the installer for one method table; its state is shared by all of them.

local type, tonumber, pairs, pcall = type, tonumber, pairs, pcall
local getn, insert, remove = table.getn, table.insert, table.remove
local lower, upper, gsub = string.lower, string.upper, string.gsub
local cos, sin, pi, floor, min = math.cos, math.sin, math.pi, math.floor, math.min

-- Steps per second an animation may change what it shows; 0 lifts the limit.
local framerate = 30

function SetMaxAnimFramerate(framesPerSec)
    local n = type(framesPerSec) ~= "boolean" and tonumber(framesPerSec)
    if not n or n < 0 then
        error("Usage: SetMaxAnimFramerate(framesPerSec)", 2)
    end
    framerate = n
end

function GetMaxAnimFramerate()
    return framerate
end

local TYPES = {
    animation = "Animation", alpha = "Alpha", translation = "Translation", scale = "Scale",
    rotation = "Rotation", path = "Path", vertexcolor = "VertexColor", flipbook = "FlipBook",
    texturecoord = "TextureCoordTranslation",
}
-- The kinds that move a draw, and the points as the core numbers them.
local MOVES = { Translation = true, Scale = true, Rotation = true, Path = true }
local POINTS = { TOPLEFT = 0, TOP = 1, TOPRIGHT = 2, LEFT = 3, CENTER = 4, RIGHT = 5,
    BOTTOMLEFT = 6, BOTTOM = 7, BOTTOMRIGHT = 8 }
local GROUP_SCRIPTS = {
    onload = true, onplay = true, onpause = true, onstop = true, onfinished = true,
    onloop = true, onupdate = true,
}

local function flag(v)
    return (v and v ~= 0) and true or false
end

local function num(v, fallback)
    local t = type(v)
    if t == "number" then return v end
    if t == "string" then return tonumber(v) or fallback end
    return fallback
end

local function report(err)
    local handler = geterrorhandler and geterrorhandler()
    if handler then handler(err) end
end

local function fire(obj, kind, a, b)
    local fn = obj.__scripts[kind]
    if fn then
        local ok, err = pcall(fn, obj, a, b)
        if not ok then report(err) end
    end
end

-- A leading `$parent` in a name is the name of the object the new one hangs under.
local function expand(name, under)
    if type(name) ~= "string" or name == "" then return nil end
    local base = under and under.GetName and under:GetName() or ""
    return (gsub(name, "^%$[pP][aA][rR][eE][nN][tT]", base or ""))
end

-- The script methods every object here shares.
local function scripted(obj, allowed)
    obj.__scripts = {}
    local function canon(kind)
        return type(kind) == "string" and allowed[lower(kind)] and lower(kind) or nil
    end
    function obj.HasScript(self, kind) return canon(kind) ~= nil end
    function obj.SetScript(self, kind, fn)
        local key = canon(kind)
        if key and (fn == nil or type(fn) == "function") then
            self.__scripts[key] = fn
            if fn and self.__group and (key == "onplay" or key == "onupdate" or key == "onfinished") then
                self.__group.__hasAnimScripts = true
            end
        end
    end
    function obj.GetScript(self, kind)
        local key = canon(kind)
        return key and self.__scripts[key] or nil
    end
    function obj.HookScript(self, kind, fn)
        local key = canon(kind)
        if not key or type(fn) ~= "function" then return end
        if self.__group and (key == "onplay" or key == "onupdate" or key == "onfinished") then
            self.__group.__hasAnimScripts = true
        end
        local earlier = self.__scripts[key]
        if not earlier then
            self.__scripts[key] = fn
            return
        end
        self.__scripts[key] = function(me, a, b)
            earlier(me, a, b)
            local ok, err = pcall(fn, me, a, b)
            if not ok then report(err) end
        end
    end
end

local function typed(obj, typeName, base)
    function obj.GetObjectType() return typeName end
    function obj.IsObjectType(self, name)
        if type(name) ~= "string" then return false end
        name = lower(name)
        return name == lower(typeName) or (base ~= nil and name == lower(base))
    end
    function obj.GetName(self) return self.__name end
end

-- ── The clock ────────────────────────────────────────────────────────────────────────────────

local playing = {}      -- the groups that advance, in the order they started
local clockFrame
local groupsOf = setmetatable({}, { __mode = "k" })   -- region -> its groups, in creation order
-- region -> { alpha = the alpha to put back, users = how many playing groups hold it }
local held = setmetatable({}, { __mode = "k" })
local tickNow = {}      -- reused per-frame snapshot table (avoids a table alloc every tick)
local tickNowLen = 0

local advance

local function tick()
    local elapsed = arg1 or 0
    -- A snapshot: a script may start or stop groups while the walk runs.
    local n = getn(playing)
    for i = 1, n do tickNow[i] = playing[i] end
    for i = n + 1, tickNowLen do tickNow[i] = nil end
    tickNowLen = n
    for i = 1, n do
        local group = tickNow[i]
        if group.__state == "playing" then advance(group, elapsed) end
    end
    if getn(playing) == 0 and clockFrame then
        clockFrame:SetScript("OnUpdate", nil)
    end
end

local function enlist(group)
    for i = 1, getn(playing) do
        if playing[i] == group then return end
    end
    insert(playing, group)
    if not clockFrame then clockFrame = CreateFrame("Frame") end
    if getn(playing) == 1 then clockFrame:SetScript("OnUpdate", tick) end
end

local function delist(group)
    for i = getn(playing), 1, -1 do
        if playing[i] == group then remove(playing, i) end
    end
    if getn(playing) == 0 and clockFrame then
        clockFrame:SetScript("OnUpdate", nil)
    end
end

-- ── Timing ───────────────────────────────────────────────────────────────────────────────────

local function span(a)
    return a.__startDelay + a.__duration + a.__endDelay
end

-- The orders in use, ascending, each with the time it starts at and how long it lasts; and the
-- length of the whole group.
local function layout(group)
    local longest, orders = {}, {}
    for i = 1, getn(group.__animations) do
        local a = group.__animations[i]
        local s = span(a)
        if not longest[a.__order] then
            longest[a.__order] = s
            insert(orders, a.__order)
        elseif s > longest[a.__order] then
            longest[a.__order] = s
        end
    end
    table.sort(orders)
    local starts, at = {}, 0
    for i = 1, getn(orders) do
        starts[orders[i]] = at
        at = at + longest[orders[i]]
    end
    return starts, at
end

local function smooth(a, p)
    local mode = a.__smoothing
    if mode == "IN" then return 1 - cos(p * pi / 2) end
    if mode == "OUT" then return sin(p * pi / 2) end
    if mode == "IN_OUT" then return (1 - cos(p * pi)) / 2 end
    return p
end

-- Where each animation stands at group time `at`: the time since its order began (negative
-- before it), and the progress that follows.
local function place(group, at)
    local starts = group.__starts
    local anims = group.__animations
    local n = group.__animCount or getn(anims)
    for i = 1, n do
        local a = anims[i]
        local t = at - (starts[a.__order] or 0)
        a.__local = t
        local p
        if a.__duration > 0 then
            p = (t - a.__startDelay) / a.__duration
            if p < 0 then p = 0 elseif p > 1 then p = 1 end
        else
            p = t >= a.__startDelay and 1 or 0
        end
        a.__progress = p
        a.__smooth = smooth(a, p)
    end
end

-- ── Targets and alpha ────────────────────────────────────────────────────────────────────────

local function isRegion(v)
    return type(v) == "table" and type(v.GetObjectType) == "function" and v.SetAlpha ~= nil
end

local function resolve(a)
    local owner = a.__group.__owner
    local how = a.__target
    local found
    if not how then
        found = owner
    elseif how.region then
        found = how.region
    elseif how.name then
        found = getglobal(expand(how.name, owner) or "")
    elseif how.childKey then
        found = owner[how.childKey]
    elseif how.key then
        -- `$parent` steps from the animation to its group, to the group's region, to that
        -- region's parent; every other part is a key.
        local at, first = a, true
        for part in string.gfind(how.key, "[^%.]+") do
            if type(at) ~= "table" then at = nil break end
            if lower(part) == "$parent" then
                if at == a then at = a.__group
                elseif at == a.__group then at = owner
                elseif at.GetParent then at = at:GetParent()
                else at = nil end
            else
                at = at[part]
            end
            first = false
        end
        found = at
    end
    if isRegion(found) then return found end
    return nil
end

local function hold(group)
    group.__holds = {}
    local anims = group.__animations
    local n = getn(anims)
    group.__animCount = n
    local hasNonAlpha = false
    local hasAnimScripts = false
    local alphaRegions
    for i = 1, n do
        local a = anims[i]
        a.__region = resolve(a) or group.__owner
        local s = a.__scripts
        if s and (s.onplay or s.onupdate or s.onfinished) then
            hasAnimScripts = true
        end
        if a.__kind == "Alpha" then
            local region = a.__region
            if not group.__holds[region] then
                group.__holds[region] = true
                if not alphaRegions then alphaRegions = {} end
                insert(alphaRegions, region)
                local entry = held[region]
                if not entry then
                    entry = { alpha = region:GetAlpha() or 1, users = 0 }
                    held[region] = entry
                end
                entry.users = entry.users + 1
            end
        else
            hasNonAlpha = true
        end
    end
    group.__hasNonAlpha = hasNonAlpha
    group.__hasAnimScripts = hasAnimScripts
    group.__alphaRegions = alphaRegions
end

-- region -> the playing groups that move it, oldest first, each with its moves
local posed = setmetatable({}, { __mode = "k" })

local function pushPose(region)
    local list, all = posed[region], nil
    for i = 1, list and getn(list) or 0 do
        local ops = list[i].ops
        if not all then
            all = ops
        elseif getn(ops) > 0 then
            local joined = {}
            for k = 1, getn(all) do joined[k] = all[k] end
            for k = 1, getn(ops) do insert(joined, ops[k]) end
            all = joined
        end
    end
    __classicapi_anim_pose(region, all)
end

-- Hoisted helpers for `along` (avoid per-call closure allocations on Path animations).
local function pathAt(points, i)
    if i < 1 then return 0, 0 end
    local pt = points[i]
    return pt.__x, pt.__y
end

local function pathSpline(p0, p1, p2, p3, f)
    local f2 = f * f
    return ((p2 - p0) * f + p1 * 2 + (p0 * 2 - p1 * 5 + p2 * 4 - p3) * f2
        + (p1 * 3 - p0 - p2 * 3 + p3) * f2 * f) * 0.5
end

-- The offset of a Path at progress `p`: straight lines from 0 through its points, or with the
-- SMOOTH curve a Catmull-Rom spline (animation/Path.cpp).
local function along(a, p)
    local points = a.__points
    local count = getn(points)
    if count == 0 then return 0, 0 end
    local t = p < 0 and -p or p
    -- 4.3.4 rounds to 1/128 before it truncates.
    local index = floor(floor(count * t * 128 + 0.5) / 128)
    local x, y
    if index >= count then
        x, y = pathAt(points, count)
    else
        local x1, y1 = pathAt(points, index)
        local x2, y2 = pathAt(points, index + 1)
        local f = count * t - index
        if a.__curve == "SMOOTH" and count > 1 then
            local x0, y0, x3, y3
            if index == 0 then x0, y0 = -x2, -y2 else x0, y0 = pathAt(points, index - 1) end
            if index == count - 1 and index ~= 0 then
                x3, y3 = x2 * 2 - x1, y2 * 2 - y1
            else
                x3, y3 = pathAt(points, index + 2)
            end
            x, y = pathSpline(x0, x1, x2, x3, f), pathSpline(y0, y1, y2, y3, f)
        else
            x, y = x1 + (x2 - x1) * f, y1 + (y2 - y1) * f
        end
    end
    if p < 0 then return -x, -y end
    return x, y
end

local function addOp(ops, len, a)
    local kind, p = a.__kind, a.__smooth
    if kind == "Translation" then
        ops[len + 1] = 1
        ops[len + 2] = (a.__x or 0) * p
        ops[len + 3] = (a.__y or 0) * p
        return len + 3
    elseif kind == "Path" then
        local x, y = along(a, p)
        ops[len + 1] = 1
        ops[len + 2] = x
        ops[len + 3] = y
        return len + 3
    else
        local o = a.__origin
        ops[len + 1] = kind == "Scale" and 2 or 3
        ops[len + 2] = o and POINTS[o[1]] or 4
        ops[len + 3] = o and o[2] or 0
        ops[len + 4] = o and o[3] or 0
        if kind == "Scale" then
            local fx, fy = a.__fromX or 1, a.__fromY or 1
            ops[len + 5] = fx + ((a.__toX or 1) - fx) * p
            ops[len + 6] = fy + ((a.__toY or 1) - fy) * p
            return len + 6
        else
            ops[len + 5] = (a.__radians or 0) * p
            return len + 5
        end
    end
end

-- Each blended channel as the client blends its byte: the start at 0, the end at 255, else
-- start + ((end - start) * t >> 8).
local function blend(from, to, t)
    if t <= 0 then return from / 255 end
    if t >= 255 then return to / 255 end
    return (from + math.floor((to - from) * t / 256)) / 255
end

-- Adds an offset to the coordinates of the texture, or of every texture below the frame; they go
-- back when the group ends.
local function slide(group, region, u, v)
    if region.SetTexCoord and region.GetTexCoord then
        group.__coords = group.__coords or {}
        local at = group.__coords[region]
        if not at then
            at = { base = { region:GetTexCoord() }, u = 0, v = 0 }
            if getn(at.base) < 8 then return end
            group.__coords[region] = at
        end
        at.u, at.v = at.u + u, at.v + v
    elseif region.GetRegions then
        for _, r in ipairs({ region:GetRegions() }) do slide(group, r, u, v) end
        for _, c in ipairs({ region:GetChildren() }) do slide(group, c, u, v) end
    end
end

-- The placed progress of every animation but the Alpha ones, in order. An animation counts once
-- its order has begun; one whose order is past stays at its end.
local function apply(group)
    if not group.__hasNonAlpha and not group.__poses and not group.__coords then return end
    local anims = group.__animations
    local n = group.__animCount or getn(anims)
    local poses = group.__poses
    local touched = group.__movedScratch
    local anyMoved = false
    for i = 1, n do
        local a = anims[i]
        local kind, region = a.__kind, a.__region
        if a.__local >= 0 and region then
            if MOVES[kind] then
                if not poses then
                    poses = {}
                    group.__poses = poses
                end
                if not touched then
                    touched = {}
                    group.__movedScratch = touched
                end
                local entry = poses[region]
                if not entry then
                    entry = { ops = {}, len = 0 }
                    poses[region] = entry
                    posed[region] = posed[region] or {}
                    insert(posed[region], entry)
                end
                local prev = touched[region] or 0
                touched[region] = addOp(entry.ops, prev, a)
                anyMoved = true
            elseif kind == "VertexColor" then
                -- A frame has no vertex colour. The colour stays when the group ends.
                if region.SetVertexColor and not region.GetFrameLevel then
                    local s, e = a.__startColor, a.__endColor
                    local t = floor(a.__smooth * 255)
                    region:SetVertexColor(blend(s[1], e[1], t), blend(s[2], e[2], t),
                        blend(s[3], e[3], t), blend(s[4], e[4], t))
                end
            elseif kind == "TextureCoordTranslation" then
                slide(group, region, (a.__x or 0) * a.__smooth, (a.__y or 0) * a.__smooth)
            elseif kind == "FlipBook" then
                local rows, columns = a.__flip[1], a.__flip[2]
                if region.SetTexCoord and rows > 0 and columns > 0 and a.__local >= a.__startDelay then
                    local count = a.__flip[3] > 0 and a.__flip[3] or rows * columns
                    local index = min(floor(count * a.__smooth), count - 1)
                    local left = math.mod(index, columns) / columns
                    local top = floor(index / columns) / rows
                    region:SetTexCoord(left, left + 1 / columns, top, top + 1 / rows)
                end
            end
        end
    end
    local coords = group.__coords
    if coords then
        for texture, at in pairs(coords) do
            local c = at.base
            texture:SetTexCoord(c[1] + at.u, c[2] + at.v, c[3] + at.u, c[4] + at.v,
                c[5] + at.u, c[6] + at.v, c[7] + at.u, c[8] + at.v)
            at.u, at.v = 0, 0
        end
    end
    if not anyMoved and not poses then return end
    for region, entry in pairs(poses) do
        local newLen = (touched and touched[region]) or 0
        if touched then touched[region] = nil end
        local ops = entry.ops
        for k = newLen + 1, entry.len or 0 do
            ops[k] = nil
        end
        entry.len = newLen
        pushPose(region)
    end
end

-- The draws go back to where the layout puts them.
local function unpose(group)
    local coords = group.__coords
    group.__coords = nil
    if coords then
        for texture, at in pairs(coords) do texture:SetTexCoord(unpack(at.base)) end
    end
    local poses = group.__poses
    if not poses then return end
    group.__poses = nil
    for region, entry in pairs(poses) do
        local list = posed[region]
        for i = getn(list), 1, -1 do
            if list[i] == entry then remove(list, i) end
        end
        if getn(list) == 0 then posed[region] = nil end
        pushPose(region)
    end
end

-- Give the held alphas back. `keep` leaves each region at the alpha the group ended on.
local function release(group, keep)
    unpose(group)
    local holds = group.__holds
    if not holds then return end
    group.__holds = nil
    for region in pairs(holds) do
        local entry = held[region]
        if entry then
            entry.users = entry.users - 1
            if entry.users <= 0 then
                held[region] = nil
                if not keep then region:SetAlpha(entry.alpha) end
            end
        end
    end
end

-- Write the alpha each held region has at the placed progress: the held alpha, then every
-- `Alpha` animation in order. One that adds a change always counts; one with a from and a to
-- counts once its order has begun, and the last such one wins.
local function paint(group)
    apply(group)
    local regions = group.__alphaRegions
    if not regions then return end
    local anims = group.__animations
    local animCount = group.__animCount or getn(anims)
    local painted = group.__painted
    for r = 1, getn(regions) do
        local region = regions[r]
        local entry = held[region]
        local alpha = entry and entry.alpha or 1
        for i = 1, animCount do
            local a = anims[i]
            if a.__kind == "Alpha" and a.__region == region then
                if a.__fromAlpha ~= nil or a.__toAlpha ~= nil then
                    if a.__local >= 0 then
                        local from, to = a.__fromAlpha or 0, a.__toAlpha or 0
                        alpha = from + (to - from) * a.__smooth
                    end
                else
                    alpha = alpha + (a.__change or 0) * a.__smooth
                end
            end
        end
        if alpha < 0 then alpha = 0 elseif alpha > 1 then alpha = 1 end
        local q = floor(alpha * 255 + 0.5)
        if painted[region] ~= q then
            painted[region] = q
            region:SetAlpha(alpha)
        end
    end
end

-- ── The group's life ─────────────────────────────────────────────────────────────────────────

local function position(group)
    local at = group.__at
    if group.__loopState == "REVERSE" then at = group.__total - at end
    place(group, at)
end

-- The scripts of the animations themselves, from where the last step left them.
local function animationScripts(group, elapsed)
    if not group.__hasAnimScripts then return end
    local anims = group.__animations
    local n = group.__animCount or getn(anims)
    for i = 1, n do
        local a = anims[i]
        local t = a.__local
        if t >= 0 and not a.__began then
            a.__began = true
            fire(a, "onplay")
        end
        if a.__began and not a.__ended then
            fire(a, "onupdate", elapsed)
            if t >= span(a) then
                a.__ended = true
                fire(a, "onfinished", false)
            end
        end
    end
end

local function rewind(group)
    local anims = group.__animations
    local n = group.__animCount or getn(anims)
    for i = 1, n do
        local a = anims[i]
        a.__began, a.__ended = nil, nil
    end
end

local function settle(group)
    group.__state = "stopped"
    group.__loopState = "NONE"
    group.__at = 0
    group.__pendingFinish = false
    group.__alphaRegions = nil
    delist(group)
    local anims = group.__animations
    local n = group.__animCount or getn(anims)
    for i = 1, n do
        local a = anims[i]
        a.__local, a.__progress, a.__smooth = -1, 0, 0
    end
    rewind(group)
end

local function finish(group)
    local requested = group.__pendingFinish
    release(group, group.__finalAlpha)
    settle(group)
    fire(group, "onfinished", requested)
end

-- One update of a group by `elapsed` seconds (Group::DoGroupUpdateWork): its animations move by
-- the step times the speed multiplier, through as many loops as the step holds. OnUpdate gets the
-- step itself.
local function step(group, elapsed)
    if elapsed < 0 then elapsed = 0 elseif elapsed > 60 then elapsed = 60 end
    local total, speed = group.__total, group.__speed
    local left, done = elapsed * speed, false
    repeat
        group.__at = group.__at + left
        left = group.__at - total
        local ended = left >= 0
        if ended then group.__at = total elseif group.__at < 0 then group.__at = 0 end
        position(group)
        paint(group)
        animationScripts(group, elapsed)
        if not ended or group.__state ~= "playing" then break end
        if group.__looping == "NONE" or group.__pendingFinish then
            done = true
            break
        end
        -- The next loop: a bounce turns round, a repeat keeps its direction.
        if group.__looping == "BOUNCE" then
            group.__loopState = group.__loopState == "REVERSE" and "FORWARD" or "REVERSE"
        end
        group.__at = 0
        rewind(group)
        fire(group, "onloop", group.__loopState)
    until left <= 0.0001 or total <= 0.0001 or group.__state ~= "playing"
    fire(group, "onupdate", elapsed)
    if done and group.__state == "playing" then finish(group) end
end

advance = function(group, elapsed)
    local owner = group.__owner
    -- A group on a region that is not on screen waits for it.
    if owner.IsVisible and not owner:IsVisible() then return end

    -- The step: every frame for a group that ignores the limit, else no more often than the
    -- limit allows, with the time between steps carried over.
    if not group.__ignoreThrottle and framerate > 0 then
        group.__carried = (group.__carried or 0) + elapsed
        if group.__carried < 1 / framerate then return end
        elapsed = group.__carried
        group.__carried = 0
    end

    step(group, elapsed)
end

-- ── Objects ──────────────────────────────────────────────────────────────────────────────────

local function highestOrder(list, fallback)
    local highest
    for i = 1, getn(list) do
        local o = list[i].__order
        if not highest or o > highest then highest = o end
    end
    return highest or fallback
end

local function newControlPoint(path, name, order)
    local point = { __path = path, __x = 0, __y = 0, __name = expand(name, path) }
    typed(point, "ControlPoint")
    function point.SetOffset(self, x, y) self.__x, self.__y = num(x, 0), num(y, 0) end
    function point.GetOffset(self) return self.__x, self.__y end
    function point.GetOrder(self) return self.__order end
    function point.GetParent(self) return self.__path end

    -- Take `order` in `into`, moving up by one every point that stands at it or after it.
    local function seat(self, into, order)
        local points = into.__points
        for i = getn(points), 1, -1 do
            if points[i] == self then remove(points, i) end
        end
        if not order then
            order = (highestOrder(points, 0)) + 1
        else
            local taken = false
            for i = 1, getn(points) do
                if points[i].__order == order then taken = true end
            end
            if taken then
                for i = 1, getn(points) do
                    if points[i].__order >= order then points[i].__order = points[i].__order + 1 end
                end
            end
        end
        if order < 1 then order = 1 elseif order > 100 then order = 100 end
        self.__order = order
        self.__path = into
        insert(points, self)
        table.sort(points, function(a, b) return a.__order < b.__order end)
    end
    function point.SetOrder(self, o)
        o = num(o)
        if o then seat(self, self.__path, math.floor(o)) end
    end
    function point.SetParent(self, into, o)
        if type(into) == "table" and into.__points then
            seat(self, into, num(o) and math.floor(num(o)) or self.__order)
        end
    end

    seat(point, path, num(order) and math.floor(num(order)) or nil)
    if point.__name then setglobal(point.__name, point) end
    return point
end

local function newAnimation(group, kind, name)
    local a = {
        __kind = kind,
        __group = group,
        __order = highestOrder(group.__animations, 1),
        __duration = 0,
        __startDelay = 0,
        __endDelay = 0,
        __smoothing = "NONE",
        __local = -1,
        __progress = 0,
        __smooth = 0,
        __name = expand(name, group),
    }
    typed(a, kind, "Animation")
    scripted(a, GROUP_SCRIPTS)
    function a.GetParent(self) return self.__group end
    function a.GetRegionParent(self) return self.__group.__owner end
    function a.GetAnimationGroup(self) return self.__group end

    function a.SetDuration(self, d) self.__duration = math.max(num(d, 0), 0) end
    function a.GetDuration(self) return self.__duration end
    function a.SetStartDelay(self, d) self.__startDelay = math.max(num(d, 0), 0) end
    function a.GetStartDelay(self) return self.__startDelay end
    function a.SetEndDelay(self, d) self.__endDelay = math.max(num(d, 0), 0) end
    function a.GetEndDelay(self) return self.__endDelay end
    function a.SetOrder(self, o)
        o = math.floor(num(o, 1))
        if o < 1 then o = 1 elseif o > 100 then o = 100 end
        self.__order = o
    end
    function a.GetOrder(self) return self.__order end
    function a.SetSmoothing(self, s)
        s = type(s) == "string" and upper(s) or "NONE"
        if s ~= "IN" and s ~= "OUT" and s ~= "IN_OUT" then s = "NONE" end
        self.__smoothing = s
    end
    function a.GetSmoothing(self) return self.__smoothing end
    function a.SetParent(self, into, o)
        if type(into) ~= "table" or not into.__animations then return end
        local old = self.__group
        local from = old.__animations
        for i = getn(from), 1, -1 do
            if from[i] == self then remove(from, i) end
        end
        old.__animCount = nil
        self.__group = into
        insert(into.__animations, self)
        into.__animCount = nil
        if num(o) then self:SetOrder(o) end
    end

    -- The target: each setter answers whether it names a region at this moment, and a name or
    -- a key is looked up again when the group plays.
    local function aim(self, how)
        local before = self.__target
        self.__target = how
        local found = resolve(self)
        if not found and how then self.__target = before end
        return found ~= nil
    end
    function a.SetTarget(self, region)
        return isRegion(region) and aim(self, { region = region }) or false
    end
    function a.SetTargetName(self, targetName)
        self.__target = { name = targetName }
        return resolve(self) ~= nil
    end
    function a.SetChildKey(self, childKey)
        self.__target = { childKey = childKey }
        return resolve(self) ~= nil
    end
    function a.SetTargetKey(self, key)
        self.__target = { key = type(key) == "string" and key or "" }
        return resolve(self) ~= nil
    end
    function a.SetTargetParent(self)
        self.__target = nil
        return true
    end
    function a.GetTarget(self) return resolve(self) or self.__group.__owner end

    if kind == "Rotation" then
        function a.SetDegrees(self, d) self.__radians = num(d, 0) * pi / 180 end
        function a.GetDegrees(self) return (self.__radians or 0) * 180 / pi end
        function a.SetRadians(self, r) self.__radians = num(r, 0) end
        function a.GetRadians(self) return self.__radians or 0 end
    end
    if kind == "Rotation" or kind == "Scale" then
        function a.SetOrigin(self, point, x, y)
            self.__origin = { type(point) == "string" and upper(point) or "CENTER", num(x, 0), num(y, 0) }
        end
        function a.GetOrigin(self)
            local o = self.__origin
            if o then return o[1], o[2], o[3] end
            return "CENTER", 0, 0
        end
    end
    if kind == "Alpha" then
        -- A from or a to makes the animation an absolute one; a change makes it additive again.
        function a.SetFromAlpha(self, v) self.__fromAlpha = num(v, 0) end
        function a.GetFromAlpha(self) return self.__fromAlpha or 0 end
        function a.SetToAlpha(self, v) self.__toAlpha = num(v, 0) end
        function a.GetToAlpha(self) return self.__toAlpha or 0 end
        function a.SetChange(self, v)
            self.__change = num(v, 0)
            self.__fromAlpha, self.__toAlpha = nil, nil
        end
        function a.GetChange(self) return self.__change or 0 end
    end
    if kind == "Scale" then
        local function floor001(v) v = num(v, 1) if v < 0.001 then v = 0.001 end return v end
        -- SetScale grows from 1 to its value, whatever a SetScaleFrom set.
        function a.SetScale(self, x, y)
            self.__fromX, self.__fromY = 1, 1
            self.__toX, self.__toY = floor001(x), floor001(y)
        end
        function a.GetScale(self) return self.__toX or 1, self.__toY or 1 end
        function a.SetScaleFrom(self, x, y) self.__fromX, self.__fromY = floor001(x), floor001(y) end
        function a.GetScaleFrom(self) return self.__fromX or 1, self.__fromY or 1 end
        function a.SetScaleTo(self, x, y) self.__toX, self.__toY = floor001(x), floor001(y) end
        function a.GetScaleTo(self) return self.__toX or 1, self.__toY or 1 end
        -- The later clients' spelling of the same two pairs.
        a.SetFromScale, a.GetFromScale = a.SetScaleFrom, a.GetScaleFrom
        a.SetToScale, a.GetToScale = a.SetScaleTo, a.GetScaleTo
    end
    if kind == "Translation" or kind == "TextureCoordTranslation" then
        function a.SetOffset(self, x, y) self.__x, self.__y = num(x, 0), num(y, 0) end
        function a.GetOffset(self) return self.__x or 0, self.__y or 0 end
    end
    if kind == "VertexColor" then
        -- Kept as bytes, opaque white until set.
        a.__startColor, a.__endColor = { 255, 255, 255, 255 }, { 255, 255, 255, 255 }
        local function bytes(color, usage)
            if type(color) ~= "table" or type(color.r) ~= "number" or type(color.g) ~= "number"
                or type(color.b) ~= "number" or type(color.a) ~= "number" then
                error(usage, 3)
            end
            local function byte(v)
                if v < 0 then v = 0 elseif v > 1 then v = 1 end
                return math.floor(v * 255 + 0.5)
            end
            return { byte(color.r), byte(color.g), byte(color.b), byte(color.a) }
        end
        local function color(c) return CreateColor(c[1] / 255, c[2] / 255, c[3] / 255, c[4] / 255) end
        function a.SetStartColor(self, c) self.__startColor = bytes(c, "Usage: self:SetStartColor(color)") end
        function a.SetEndColor(self, c) self.__endColor = bytes(c, "Usage: self:SetEndColor(color)") end
        function a.GetStartColor(self) return color(self.__startColor) end
        function a.GetEndColor(self) return color(self.__endColor) end
    end
    if kind == "FlipBook" then
        a.__flip = { 0, 0, 0, 0, 0 }
        for i, field in pairs({ "Rows", "Columns", "Frames", "FrameWidth", "FrameHeight" }) do
            local at, name = i, "FlipBook" .. field
            a["Set" .. name] = function(self, n)
                n = tonumber(n)
                if not n or n < 0 then error("Usage: self:Set" .. name .. "(value)", 2) end
                self.__flip[at] = math.floor(n)
            end
            a["Get" .. name] = function(self) return self.__flip[at] end
        end
    end
    if kind == "Path" then
        a.__points = {}
        a.__curve = "NONE"
        function a.SetCurve(self, curve)
            self.__curve = (type(curve) == "string" and upper(curve) == "SMOOTH") and "SMOOTH" or "NONE"
        end
        function a.GetCurve(self) return self.__curve end
        function a.CreateControlPoint(self, pointName, template, order)
            return newControlPoint(self, pointName, order)
        end
        function a.GetControlPoints(self) return unpack(self.__points) end
        function a.GetMaxOrder(self) return highestOrder(self.__points, 0) end
    end

    -- An animation has no clock of its own: its play state is its group's.
    function a.Play(self) self.__group:Play() end
    function a.Stop(self) self.__group:Stop() end
    function a.Restart(self, reverse, offset) self.__group:Restart(reverse, offset) end
    function a.SetPlaying(self, play) self.__group:SetPlaying(play) end
    function a.Pause(self) self.__group:Pause() end
    function a.IsStopped(self) return self.__group.__state == "stopped" end
    function a.IsPaused(self) return self.__group.__state == "paused" end
    function a.IsPlaying(self)
        local t = self.__local
        return self.__group.__state == "playing" and t >= self.__startDelay
            and t < self.__startDelay + self.__duration
    end
    function a.IsDelaying(self)
        local t = self.__local
        if self.__group.__state == "stopped" or t < 0 then return false end
        return t < self.__startDelay
            or (t >= self.__startDelay + self.__duration and t < span(self))
    end
    function a.IsDone(self)
        return self.__group.__state ~= "stopped" and self.__local >= span(self)
    end
    function a.GetElapsed(self)
        local t = self.__local - self.__startDelay
        if t < 0 then return 0 end
        if t > self.__duration then return self.__duration end
        return t
    end
    function a.GetProgress(self) return self.__progress end
    function a.GetProgressWithDelay(self)
        local whole, t = span(self), self.__local
        if t <= 0 then return 0 end
        if whole <= 0 or t >= whole then return 1 end
        return t / whole
    end
    function a.GetSmoothProgress(self) return self.__smooth end
    -- Holds until the group's next step works the progress out again.
    function a.SetSmoothProgress(self, p)
        p = num(p, 0)
        if p < 0 then p = 0 elseif p > 1 then p = 1 end
        self.__smooth = p
        if self.__group.__state ~= "stopped" then paint(self.__group) end
    end

    if a.__name then setglobal(a.__name, a) end
    insert(group.__animations, a)
    group.__animCount = nil
    return a
end

local function newGroup(owner, name)
    local g = {
        __owner = owner,
        __animations = {},
        __looping = "NONE",
        __loopState = "NONE",
        __state = "stopped",
        __speed = 1,
        __at = 0,
        __total = 0,
        __starts = {},
        __painted = {},
        __offsetX = 0,
        __offsetY = 0,
        __name = expand(name, owner),
    }
    typed(g, "AnimationGroup")
    scripted(g, GROUP_SCRIPTS)
    function g.GetParent(self) return self.__owner end

    function g.CreateAnimation(self, kind, animName, template)
        local known = type(kind) == "string" and TYPES[lower(kind)] or "Animation"
        return newAnimation(self, known, animName)
    end
    function g.GetAnimations(self) return unpack(self.__animations) end
    function g.GetMaxOrder(self) return highestOrder(self.__animations, 0) end

    function g.SetLooping(self, mode)
        mode = type(mode) == "string" and upper(mode) or "NONE"
        if mode ~= "REPEAT" and mode ~= "BOUNCE" then mode = "NONE" end
        self.__looping = mode
    end
    function g.GetLooping(self) return self.__looping end
    function g.GetLoopState(self) return self.__loopState end
    function g.GetDuration(self)
        local _, total = layout(self)
        return total
    end
    function g.SetInitialOffset(self, x, y) self.__offsetX, self.__offsetY = num(x, 0), num(y, 0) end
    function g.GetInitialOffset(self) return self.__offsetX, self.__offsetY end
    function g.SetIgnoreFramerateThrottle(self, ignore) self.__ignoreThrottle = flag(ignore) end
    function g.GetIgnoreFramerateThrottle(self) return self.__ignoreThrottle or false end
    function g.SetToFinalAlpha(self, keep) self.__finalAlpha = flag(keep) end
    function g.IsSetToFinalAlpha(self) return self.__finalAlpha or false end

    -- Play([reverse [, offset]]): from the start, forwards or backwards, `offset` seconds in. A
    -- paused group goes on from where it stands. A playing one that does not loop turns round
    -- where it is when asked the other way.
    function g.Play(self, reverse, offset)
        if getn(self.__animations) == 0 then return end
        local way = flag(reverse) and "REVERSE" or "FORWARD"
        if self.__state == "playing" then
            if way ~= self.__loopState and self.__looping == "NONE" then
                self.__loopState = way
                self.__at = self.__total - self.__at
                rewind(self)
            end
            return
        end
        offset = num(offset, 0)
        if self.__state == "paused" then
            self.__state = "playing"
            enlist(self)
            fire(self, "onplay")
            if offset > 0 and self.__state == "playing" then step(self, offset) end
            return
        end
        self.__starts, self.__total = layout(self)
        self.__state = "playing"
        self.__loopState = way
        self.__at = 0
        self.__carried = 0
        self.__pendingFinish = false
        self.__painted = {}
        rewind(self)
        hold(self)
        position(self)
        paint(self)
        enlist(self)
        fire(self, "onplay")
        if offset > 0 and self.__total > 0.0001 and self.__state == "playing" then step(self, offset) end
    end
    function g.Pause(self)
        if self.__state ~= "playing" then return end
        self.__state = "paused"
        delist(self)
        fire(self, "onpause")
    end
    function g.Resume(self)
        if self.__state == "paused" then self:Play() end
    end
    local function stop(self, requested)
        if self.__state == "stopped" then return end
        release(self, false)
        settle(self)
        for i = 1, getn(self.__animations) do fire(self.__animations[i], "onstop", requested) end
        fire(self, "onstop", requested)
    end
    function g.Stop(self) stop(self, true) end
    function g.SetPlaying(self, play)
        if flag(play) then self:Play() else self:Stop() end
    end
    -- The group has no animations and no duration left; what it was playing stops.
    function g.RemoveAnimations(self)
        stop(self, false)
        self.__animations = {}
        self.__animCount = 0
        self.__starts, self.__total = {}, 0
    end
    -- End at the end of the loop in hand, where a looping group would have gone round again.
    function g.Finish(self)
        if self.__state == "stopped" then return end
        self.__pendingFinish = true
    end
    function g.Restart(self, reverse, offset)
        self:Stop()
        self:Play(reverse, offset)
    end
    function g.IsReverse(self) return self.__loopState == "REVERSE" end
    function g.GetElapsed(self) return self.__at end
    function g.SetAnimationSpeedMultiplier(self, speed)
        speed = tonumber(speed)
        if not speed then
            error("Usage: self:SetAnimationSpeedMultiplier(animationSpeedMultiplier)", 2)
        end
        self.__speed = speed
    end
    function g.GetAnimationSpeedMultiplier(self) return self.__speed end
    function g.IsPlaying(self) return self.__state == "playing" end
    function g.IsPaused(self) return self.__state == "paused" end
    function g.IsDone(self)
        return self.__state ~= "stopped" and self.__at >= self.__total
    end
    function g.IsPendingFinish(self) return self.__pendingFinish or false end
    function g.GetProgress(self)
        if self.__state == "stopped" or self.__total <= 0 then return 0 end
        return self.__at / self.__total
    end

    if g.__name then setglobal(g.__name, g) end
    local list = groupsOf[owner]
    if not list then
        list = {}
        groupsOf[owner] = list
    end
    insert(list, g)
    return g
end

local function stopAll(region)
    local list = groupsOf[region]
    if list then
        for i = 1, getn(list) do
            if list[i].__state ~= "stopped" then list[i]:Stop() end
        end
    end
    if region.GetRegions then
        local regions = { region:GetRegions() }
        for i = 1, getn(regions) do stopAll(regions[i]) end
    end
    if region.GetChildren then
        local children = { region:GetChildren() }
        for i = 1, getn(children) do stopAll(children[i]) end
    end
end

return function(m)
    function m.CreateAnimationGroup(self, name, template)
        return newGroup(self, name)
    end
    function m.GetAnimationGroups(self)
        local list = groupsOf[self]
        if list then return unpack(list) end
    end
    -- Every playing group of the region and, for a frame, of everything inside it.
    function m.StopAnimating(self)
        stopAll(self)
    end
end
