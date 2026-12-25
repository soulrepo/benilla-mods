-- ModelScene and its actors (model/Scene.cpp, model/SceneActor.cpp) over ui/modelscene.rs. The
-- state and the arithmetic live here; a scene is a PlayerModel pane that draws its actors, an actor
-- a DressUpModel pane that draws on its scene.
--
-- Not here: the replay stage of the original (world models, terrain, water, movers, spell casts,
-- the ground's shadows, circles and reticles, names over heads): those calls check and keep what
-- they are given, and draw nothing.

local insert, remove, getn = table.insert, table.remove, table.getn
local sin, cos, abs, sqrt, floor = math.sin, math.cos, math.abs, math.sqrt, math.floor
local EPSILON = 2.3841858e-07
local FADE_MS = 2000
local ANIMATION_END = 1866

local scenes = setmetatable({}, { __mode = "k" })  -- scene frame -> state
local actors = setmetatable({}, { __mode = "k" })  -- actor frame -> state

local function truthy(v) return v ~= nil and v ~= false end
local function trunc(v) if v < 0 then return -floor(-v) end return floor(v) end
local function clamp1(v) if not (v > 0) then return 0 elseif v > 1 then return 1 end return v end
local function byte(v) return floor(clamp1(v) * 255 + 0.5) end
local function report(err) local h = geterrorhandler and geterrorhandler() if h then h(err) end end

local function usage(text) error("Usage: " .. text, 4) end
local function num(v, text) return tonumber(v) or usage(text) end
local function int(v, text) return trunc(num(v, text)) end
local function bool(v, text) if v == nil then usage(text) end return v ~= false end
local function vec(text, a, b, c) return { num(a, text), num(b, text), num(c, text) } end

local function run(f, self, ...)
    local saved = this
    this = self
    local n, args = arg.n, arg
    local ok, err = xpcall(function() return f(self, unpack(args, 1, n)) end, report)
    this = saved
    return ok, err
end

-- ── The driver: the models' news, then each shown scene's frame ─────────────────────────────

local finishLoad, updateActor, playNow
local driver

local function fireTimers(s)
    local due
    for i = 1, getn(s.timers) do
        local t = s.timers[i]
        if t.cancelled or s.clock >= t.at then due = true break end
    end
    if not due then return end
    local list = s.timers
    s.timers = {}
    local keep = {}
    for i = 1, getn(list) do
        local t = list[i]
        if not t.cancelled and s.clock >= t.at then
            if t.left then t.left = t.left - 1 end
            run(function() t.callback(t.handle) end)
            if t.every and not t.cancelled and not (t.left and t.left <= 0) then
                t.at = s.clock + t.every
                insert(keep, t)
            else
                t.cancelled = true
            end
        elseif not t.cancelled then
            insert(keep, t)
        end
    end
    for i = 1, getn(s.timers) do insert(keep, s.timers[i]) end
    s.timers = keep
end

local actorAtCursor
local function hover(frame, s)
    local enter = __classicapi_tooltip_script(frame, "OnActorEnter")
    local leave = __classicapi_tooltip_script(frame, "OnActorLeave")
    local now
    if (enter or leave) and GetMouseFocus() == frame then now = actorAtCursor(frame, s) end
    local was = s.hovered
    if now == was then return end
    s.hovered = now
    if was and leave then run(leave, frame, was) end
    if now and enter and s.hovered == now then run(enter, frame, now) end
end

local function tick()
    local elapsed = arg1
    local news = __classicapi_actor_events()
    if news then
        for i = 1, getn(news), 2 do
            local a = actors[news[i]]
            if a and a.model then
                if news[i + 1] then a.arrived = true else a.finished = true end
            end
        end
    end
    for frame, s in pairs(scenes) do
        if frame:IsVisible() then
            s.clock = s.clock + elapsed
            fireTimers(s)
            local list = {}
            for i = 1, getn(s.actors) do list[i] = s.actors[i] end
            for i = 1, getn(list) do updateActor(list[i], actors[list[i]], elapsed, s) end
            hover(frame, s)
        end
    end
end

-- ── The scene ───────────────────────────────────────────────────────────────────────────────

local function pushCamera(frame, s)
    local p, f, u, v, t = s.eye, s.forward, s.up, s.insets, s.shift
    __classicapi_scene(frame, p[1], p[2], p[3], f[1], f[2], f[3], u[1], u[2], u[3], s.fov, s.near, s.far,
        v[1], v[2], v[3], v[4], t[1], t[2])
end

local function pushLight(frame, s)
    local v, a, d = s.lightType == 1 and s.lightPosition or s.lightDirection, s.ambient, s.diffuse
    __classicapi_scene_light(frame, s.lightVisible, s.lightType == 1, v[1], v[2], v[3], a[1], a[2], a[3],
        d[1], d[2], d[3])
end

local function pushFog(frame, s)
    __classicapi_scene_fog(frame, s.fogColor[1] * 65536 + s.fogColor[2] * 256 + s.fogColor[3], s.fogNear, s.fogFar)
end

local function orientation(yaw, pitch, roll)
    local cy, sy, cp, sp, cr, sr = cos(yaw), sin(yaw), cos(pitch), sin(pitch), cos(roll), sin(roll)
    local r0, u0 = { -sy, cy, 0 }, { sp * cy, sp * sy, cp }
    local right, up = {}, {}
    for i = 1, 3 do
        right[i] = cr * r0[i] + sr * u0[i]
        up[i] = cr * u0[i] - sr * r0[i]
    end
    return { cp * cy, cp * sy, -sp }, right, up
end

local function dot(a, b) return a[1] * b[1] + a[2] * b[2] + a[3] * b[3] end

-- WorldScale: what the clips are divided by.
local function worldScale(frame)
    local aspect = GetScreenWidth() / GetScreenHeight()
    local scale = frame:GetModelScale() * frame:GetEffectiveScale() / sqrt(aspect * aspect + 1) * 5 / 3
    if scale > 0.01 then return scale end
    return 0.01
end

-- The view's half openings, and where a point falls: right and up as fractions of them, and depth.
local function lens(s, aspect)
    local tan = math.tan(s.fov / sqrt(aspect * aspect + 1) / 2)
    return tan * aspect, tan
end

local function setAxes(s, forward, right, up)
    for _, v in ipairs({ forward, right, up }) do
        if not (abs(dot(v, v) - 1) < 0.001) then return end
    end
    -- The original compares single precision numbers.
    if not (abs(dot(forward, right)) < 1e-6 and abs(dot(forward, up)) < 1e-6 and abs(dot(right, up)) < 1e-6) then
        return
    end
    s.forward, s.right, s.up = forward, right, up
    return true
end

local S = {}

local function named(frame) return frame:GetName() or "<unnamed>" end

function S:GetObjectType() return "ModelScene" end
function S:IsObjectType(kind)
    kind = string.lower(tostring(kind))
    return kind == "modelscene" or kind == "frame" or kind == "region" or kind == "scriptregion"
        or kind == "scriptobject" or kind == "object" or kind == "framescriptobject"
end

function S:SetCameraPosition(x, y, z)
    scenes[self].eye = vec("self:SetCameraPosition(position)", x, y, z)
    pushCamera(self, scenes[self])
end
function S:SetCameraOrientationByYawPitchRoll(yaw, pitch, roll)
    local text = "self:SetCameraOrientationByYawPitchRoll(yaw, pitch, roll)"
    setAxes(scenes[self], orientation(num(yaw, text), num(pitch, text), num(roll, text)))
    pushCamera(self, scenes[self])
end
function S:SetCameraOrientationByAxisVectors(fx, fy, fz, rx, ry, rz, ux, uy, uz)
    local text = "self:SetCameraOrientationByAxisVectors(forward, right, up)"
    if not setAxes(scenes[self], vec(text, fx, fy, fz), vec(text, rx, ry, rz), vec(text, ux, uy, uz)) then
        error(named(self) .. ":SetCameraOrientationByAxisVectors(): Each vector must be orthonormal", 2)
    end
    pushCamera(self, scenes[self])
end
for method, key in pairs({
    GetCameraPosition = "eye", GetCameraForward = "forward", GetCameraRight = "right", GetCameraUp = "up",
    GetLightDirection = "lightDirection", GetLightPosition = "lightPosition",
    GetLightAmbientColor = "ambient", GetLightDiffuseColor = "diffuse",
    GetViewTranslation = "shift", GetViewInsets = "insets",
}) do
    local k = key
    S[method] = function(self) return unpack(scenes[self][k]) end
end
for method, key in pairs({
    GetCameraFieldOfView = "fov", GetCameraNearClip = "near", GetCameraFarClip = "far", GetFogNear = "fogNear",
    GetFogFar = "fogFar", GetLightType = "lightType", IsLightVisible = "lightVisible",
    GetAllowOverlappedModels = "overlap", GetGroundTerrain = "ground", GetSceneTime = "clock",
    GetPlayWorldModelSounds = "worldSounds", GetSoundListenerActor = "listener",
}) do
    local k = key
    S[method] = function(self) return scenes[self][k] end
end
function S:SetCameraFieldOfView(v)
    v = num(v, "self:SetCameraFieldOfView(fov)")
    if not (v > 0) then v = 0 elseif v > 6.2831855 then v = 6.2831855 end
    scenes[self].fov = v
    pushCamera(self, scenes[self])
end
function S:SetCameraNearClip(v)
    scenes[self].near = num(v, "self:SetCameraNearClip(clip)")
    pushCamera(self, scenes[self])
end
function S:SetCameraFarClip(v)
    scenes[self].far = num(v, "self:SetCameraFarClip(clip)")
    pushCamera(self, scenes[self])
end
function S:SetViewInsets(l, r, t, b)
    local text = "self:SetViewInsets(left, right, top, bottom)"
    scenes[self].insets = { num(l, text), num(r, text), num(t, text), num(b, text) }
    pushCamera(self, scenes[self])
end
function S:SetViewTranslation(x, y)
    local text = "self:SetViewTranslation(translationX, translationY)"
    scenes[self].shift = { num(x, text), num(y, text) }
    pushCamera(self, scenes[self])
end

local LAYERS = { BACKGROUND = 1, BORDER = 1, ARTWORK = 1, OVERLAY = 1, HIGHLIGHT = 1 }
function S:SetDrawLayer(layer)
    layer = type(layer) == "string" and string.upper(layer)
    if not layer or not LAYERS[layer] then error("Usage: self:SetDrawLayer(layer)", 2) end
    scenes[self].layer = layer
end
function S:GetDrawLayer() return scenes[self].layer, 0 end

function S:SetLightType(kind)
    kind = int(kind, "self:SetLightType(lightType)")
    if kind < 0 or kind > 1 then error("Usage: self:SetLightType(lightType)", 2) end
    scenes[self].lightType = kind
    pushLight(self, scenes[self])
end
function S:SetLightVisible(on)
    scenes[self].lightVisible = truthy(on)
    pushLight(self, scenes[self])
end
function S:SetLightDirection(x, y, z)
    local v = vec("self:SetLightDirection(direction)", x, y, z)
    local len = dot(v, v)
    if len > EPSILON then
        len = sqrt(len)
        v = { v[1] / len, v[2] / len, v[3] / len }
    end
    scenes[self].lightDirection = v
    pushLight(self, scenes[self])
end
function S:SetLightPosition(x, y, z)
    scenes[self].lightPosition = vec("self:SetLightPosition(position)", x, y, z)
    pushLight(self, scenes[self])
end
local function quantized(v) return { byte(v[1]) / 255, byte(v[2]) / 255, byte(v[3]) / 255 } end
function S:SetLightAmbientColor(r, g, b)
    scenes[self].ambient = quantized(vec("self:SetLightAmbientColor(color)", r, g, b))
    pushLight(self, scenes[self])
end
function S:SetLightDiffuseColor(r, g, b)
    scenes[self].diffuse = quantized(vec("self:SetLightDiffuseColor(color)", r, g, b))
    pushLight(self, scenes[self])
end
function S:SetFogColor(r, g, b)
    local v = vec("self:SetFogColor(color)", r, g, b)
    scenes[self].fogColor = { byte(v[1]), byte(v[2]), byte(v[3]) }
    pushFog(self, scenes[self])
end
function S:GetFogColor()
    local c = scenes[self].fogColor
    return c[1] / 255, c[2] / 255, c[3] / 255
end
function S:SetFogNear(v)
    scenes[self].fogNear = num(v, "self:SetFogNear(near)")
    pushFog(self, scenes[self])
end
function S:SetFogFar(v)
    scenes[self].fogFar = num(v, "self:SetFogFar(far)")
    pushFog(self, scenes[self])
end
function S:ClearFog()
    scenes[self].fogNear, scenes[self].fogFar = 1e7, 1e8
    pushFog(self, scenes[self])
end

function S:SetAllowOverlappedModels(on)
    scenes[self].overlap = bool(on, "self:SetAllowOverlappedModels(allowOverlappedModels)")
end
function S:SetPaused(on, global)
    on = bool(on, "self:SetPaused(paused [, affectsGlobalPause])")
    for _, actor in ipairs(scenes[self].actors) do actor:SetPaused(on, global) end
end
function S:SetDesaturation(v)
    v = num(v, "self:SetDesaturation(strength)")
    for _, actor in ipairs(scenes[self].actors) do actor:SetDesaturation(v) end
end

-- Timers on the scene's own clock, which stands still while the scene is hidden.
local Handle = {}
Handle.__index = Handle
function Handle:Cancel() self.__timer.cancelled = true end
function Handle:IsCancelled() return self.__timer.cancelled == true end
function Handle:Invoke(...) return self.__timer.callback(unpack(arg)) end

local function schedule(self, name, text, seconds, callback, every, left)
    seconds = tonumber(seconds)
    if not seconds or type(callback) ~= "function" then error("Usage: " .. text, 3) end
    if seconds < 0 then error(name .. "(): scene:" .. name .. " requires a non-negative duration", 3) end
    if seconds > 4294967 then error(name .. "(): scene:" .. name .. " duration is too large", 3) end
    local s = scenes[self]
    local t = { at = s.clock + seconds, callback = callback, every = every and seconds, left = left }
    insert(s.timers, t)
    if name ~= "After" then
        t.handle = setmetatable({ __timer = t }, Handle)
        return t.handle
    end
end
function S:After(seconds, f) schedule(self, "After", "scene:After(seconds, callback)", seconds, f) end
function S:NewTimer(seconds, f)
    return schedule(self, "NewTimer", "local cbObject = scene:NewTimer(seconds, callback)", seconds, f)
end
function S:NewTicker(seconds, f, iterations)
    local text = "local cbObject = scene:NewTicker(seconds, callback [, iterations])"
    if iterations ~= nil and not tonumber(iterations) then error("Usage: " .. text, 2) end
    local left = tonumber(iterations)
    if left == 0 then left = nil end
    return schedule(self, "NewTicker", text, seconds, f, true, left)
end

-- The points: in pixels from the bottom left, and how near between the clips.
function S:Project3DPointTo2D(x, y, z)
    local p, s = vec("self:Project3DPointTo2D(pointX, pointY, pointZ)", x, y, z), scenes[self]
    local width, height = self:GetWidth(), self:GetHeight()
    if not (width > 0 and height > 0 and s.fov > 0) then return end
    local d = { p[1] - s.eye[1], p[2] - s.eye[2], p[3] - s.eye[3] }
    local w = dot(d, s.forward)
    if not (abs(w) >= 0.001) then return end
    local across, down = lens(s, width / height)
    -- The original's `right` points to the picture's left.
    local px = -dot(d, s.right) / (w * across)
    local py = dot(d, s.up) / (w * down)
    local pixel = self:GetEffectiveScale()
    local scale = worldScale(self)
    local near, far = s.near / scale, s.far / scale
    return (px + 1) / 2 * width * pixel, (py + 1) / 2 * height * pixel,
        far ~= near and (far - w) / (far - near) or 0
end

local function cursorRay(self, s)
    if not self:IsVisible() then return end
    local left, bottom, width, height = self:GetLeft(), self:GetBottom(), self:GetWidth(), self:GetHeight()
    if not left or not (width > 0 and height > 0 and s.fov > 0) then return end
    local mx, my = GetCursorPosition()
    local scale = self:GetEffectiveScale()
    local x, y = (mx / scale - left) / width, (my / scale - bottom) / height
    if x < 0 or x > 1 or y < 0 or y > 1 then return end
    -- Into the part of the frame the insets and the translation leave.
    local l, r = s.insets[1] + s.shift[1], 1 - s.insets[2] + s.shift[1]
    local b, t = s.insets[4] + s.shift[2], 1 - s.insets[3] + s.shift[2]
    if not (r > l and t > b) then return end
    x, y = (x - l) / (r - l) * 2 - 1, (y - b) / (t - b) * 2 - 1
    local across, down = lens(s, width * (r - l) / (height * (t - b)))
    local ray = {}
    for i = 1, 3 do ray[i] = s.forward[i] - x * across * s.right[i] + y * down * s.up[i] end
    local F = worldScale(self)
    return ray, s.near / F, s.far / F
end

function S:GetCursorRay()
    local s = scenes[self]
    local ray, near, far = cursorRay(self, s)
    if not ray then return end
    local e = s.eye
    return e[1] + ray[1] * near, e[2] + ray[2] * near, e[3] + ray[3] * near,
        e[1] + ray[1] * far, e[2] + ray[2] * far, e[3] + ray[3] * far
end

-- ── Where an actor stands: 3 by 4 matrices, by rows ─────────────────────────────────────────

local function mul(a, b)
    local m = {}
    for i = 0, 2 do
        for j = 1, 4 do
            local v = a[i * 4 + 1] * b[j] + a[i * 4 + 2] * b[4 + j] + a[i * 4 + 3] * b[8 + j]
            if j == 4 then v = v + a[i * 4 + 4] end
            m[i * 4 + j] = v
        end
    end
    return m
end
local function point(m, x, y, z)
    return m[1] * x + m[2] * y + m[3] * z + m[4], m[5] * x + m[6] * y + m[7] * z + m[8],
        m[9] * x + m[10] * y + m[11] * z + m[12]
end

local function drawnScale(a) return a.scale * (a.areaScale or 1) end

local function centre(a)
    local c = { 0, 0, 0 }
    if a.loaded then
        for i = 1, 3 do if a.useCenter[i] then c[i] = a.centre[i] end end
    end
    return c
end

local function ownMatrix(a)
    local cy, sy = cos(a.yaw), sin(a.yaw)
    local cp, sp = cos(a.pitch), sin(a.pitch)
    local cr, sr = cos(a.roll), sin(a.roll)
    local k, p, c = drawnScale(a), a.position, centre(a)
    -- Yaw, pitch about +Y, roll about +X.
    local r = {
        cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr,
        sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr,
        -sp, cp * sr, cp * cr,
    }
    local m = {}
    for i = 0, 2 do
        local sum = p[i + 1] * a.scale
        for j = 1, 3 do
            m[i * 4 + j] = r[i * 3 + j] * k
            sum = sum - m[i * 4 + j] * c[j]
        end
        m[i * 4 + 4] = sum
    end
    return m
end

-- With what it hangs from; an attachment where it is now, else where the model at rest has it.
local function placed(actor, a, depth)
    local m = ownMatrix(a)
    if not a.on or depth > 8 then return m end
    local parent = actors[a.on]
    local base = placed(a.on, parent, depth + 1)
    local at = parent.facts and parent.facts.attachments[a.onId] or { 0, 0, 0 }
    local x, y, z = point(base, at[1], at[2], at[3])
    base[4], base[8], base[12] = x, y, z
    return mul(base, m)
end

local function activeBox(a)
    local f = a.facts
    if not f then return end
    local b = a.preferCollision and f.collision
    if b and (b[1] ~= b[4] or b[2] ~= b[5] or b[3] ~= b[6]) then return b end
    local row = f.sequences[a.animation]
    return row and (row[a.variation < 0 and 0 or a.variation] or row[0]) or nil
end

-- The nearest actor whose box the cursor's ray meets.
actorAtCursor = function(self, s)
    local ray = cursorRay(self, s)
    if not ray then return end
    local best, bestAt
    for _, actor in ipairs(s.actors) do
        local a = actors[actor]
        local b = a.shown and a.model and (activeBox(a) or a.facts and a.facts.box)
        if b then
            local m = placed(actor, a, 0)
            local d = { s.eye[1] - m[4], s.eye[2] - m[8], s.eye[3] - m[12] }
            local low, high = 0, 1e30
            for j = 1, 3 do
                -- The inverse of a turn and one scale: its transpose over the scale squared.
                local col = { m[j], m[4 + j], m[8 + j] }
                local k = dot(col, col)
                local o, v = dot(d, col) / k, dot(ray, col) / k
                if abs(v) < 1e-9 then
                    if o < b[j] or o > b[j + 3] then high = -1 end
                else
                    local t0, t1 = (b[j] - o) / v, (b[j + 3] - o) / v
                    if t0 > t1 then t0, t1 = t1, t0 end
                    if t0 > low then low = t0 end
                    if t1 < high then high = t1 end
                end
            end
            if high >= low and (not bestAt or low < bestAt) then best, bestAt = actor, low end
        end
    end
    return best
end
function S:GetActorAtCursor() return actorAtCursor(self, scenes[self]) end

function S:GetActorsInRadius(x, y, z, r)
    local text = "self:GetActorsInRadius(pointX, pointY, pointZ, radius)"
    local p, radius, hits = vec(text, x, y, z), num(r, text), {}
    for i, actor in ipairs(scenes[self].actors) do
        local a = actors[actor]
        if a.shown and a.model then
            local d = 0
            for j = 1, 3 do d = d + (a.position[j] * a.scale - p[j]) ^ 2 end
            if d <= radius * radius then insert(hits, { d, i, actor }) end
        end
    end
    table.sort(hits, function(u, v) if u[1] ~= v[1] then return u[1] < v[1] end return u[2] < v[2] end)
    local list = {}
    for i, hit in ipairs(hits) do list[i] = hit[3] end
    return list
end

-- The replay stage's calls, kept and answered as for a scene without a world.
function S:SetMoveMarker(x, y, z)
    scenes[self].marker = vec("self:SetMoveMarker(pointX, pointY, pointZ)", x, y, z)
end
function S:ClearMoveMarker() scenes[self].marker = nil end
function S:GetMoveMarker() if scenes[self].marker then return unpack(scenes[self].marker) end end
function S:SetGroundTerrain(id)
    scenes[self].ground = id ~= nil and int(id, "self:SetGroundTerrain([terrainTypeID])") or nil
end
function S:SetPlayWorldModelSounds(on) scenes[self].worldSounds = truthy(on) end
function S:SetSoundListenerActor(actor)
    if actor ~= nil and not actors[actor] then error("Usage: self:SetSoundListenerActor([actor])", 2) end
    scenes[self].listener = actor
end
function S:SetWorldTimeOfDay(v) scenes[self].time = num(v, "self:SetWorldTimeOfDay(time)") end
function S:ClearWorldTimeOfDay() scenes[self].time = nil end
function S:GetWorldTimeOfDay() return scenes[self].time end
function S:SetWorldModel() return false end
function S:SetWorldModelByMapID() return false end
function S:SetWorldTerrain() return false end
function S:ClearWorldModel() end
function S:ClearWorldTerrain() end
function S:TraceSegment(a, b, c, d, e, f)
    local text = "self:TraceSegment(startX, startY, startZ, endX, endY, endZ)"
    vec(text, a, b, c) vec(text, d, e, f)
end
function S:GetLiquidAtPoint(x, y, z) vec("self:GetLiquidAtPoint(pointX, pointY, pointZ)", x, y, z) end
function S:SweepCollider() end

-- ── Actors ──────────────────────────────────────────────────────────────────────────────────

local SCRIPTS = {}
for _, name in ipairs({ "OnLoad", "OnUpdate", "OnModelLoading", "OnModelLoaded", "OnModelCleared",
    "OnAnimFinished", "OnSpellVisualImpact", "OnMoveFinished" }) do
    SCRIPTS[string.lower(name)] = true
end

local function fire(actor, a, script, ...)
    local f = a.scripts[script]
    if f then run(f, actor, unpack(arg)) end
end

local function fade(a)
    if not a.fading then return 1 end
    local x = clamp1(1 - (a.sceneState.clock - a.fading) * 1000 / FADE_MS)
    return x
end

local function push(actor, a)
    local alpha = a.alpha
    if a.fading then
        local x = clamp1(fade(a) * alpha)
        alpha = (3 - (x + x)) * x * x
    end
    local p, c = a.position, centre(a)
    -- Its place carries only the actor's own scale; a spell area's model is resized about it.
    local k, own = drawnScale(a), a.scale
    __classicapi_actor(actor, a.scene, a.on, a.onId or 0, next(a.lit) ~= nil, a.paused or a.globalPaused,
        a.seats, p[1] * own / k, p[2] * own / k, p[3] * own / k, a.yaw, a.pitch, a.roll, k,
        c[1], c[2], c[3], alpha, a.speed)
end

local native = {}  -- the pane's own methods
local A = {}

playNow = function(actor, a)
    if not a.model then return end
    a.finished = nil
    __classicapi_actor_play(actor, a.animation, a.variation, a.blend == 1, a.offset * 1000)
end

-- A new model is on its way (Actor::SetModel): what belonged to the old one goes.
local function release(actor, a)
    if not a.model then return end
    a.model, a.loaded, a.arrived, a.finished, a.facts, a.guid, a.me, a.area, a.areaScale,
        a.areaRadius = nil
    a.paused, a.globalPaused, a.path, a.displayScale = false, false, "", 1
    a.centre = { 0, 0, 0 }
    -- What hangs from a model that goes hangs from nothing.
    a.on = nil
    for _, other in ipairs(a.sceneState.actors) do
        local o = actors[other]
        if o.on == actor then
            o.on = nil
            push(other, o)
        end
    end
end
local function begin(actor, a, path)
    a.model, a.path = true, path or ""
    push(actor, a)
    a.kitSerial = a.kit ~= 0 and __classicapi_actor_kit(actor, 0, a.kit, a.kitOnce) or 0
    playNow(actor, a)
    fire(actor, a, "onmodelloading")
end

finishLoad = function(actor, a)
    a.arrived = nil
    if a.loaded then return end
    a.facts = __classicapi_actor_facts(actor)
    a.loaded = true
    if a.areaRadius then
        local reach = a.facts and a.facts.radius or 0
        a.areaScale = reach > 0 and a.areaRadius / reach or 1
    end
    if a.area and a.facts and a.facts.sequences[158] and not a.facts.sequences[0] then
        a.animation = 158 -- Hold
        playNow(actor, a)
    end
    local b = activeBox(a)
    for i = 1, 3 do
        a.centre[i] = b and (b[i] + b[i + 3]) / 2 or 0
    end
    push(actor, a)
    fire(actor, a, "onmodelloaded")
end

updateActor = function(actor, a, elapsed, s)
    if not a then return end
    if a.arrived then finishLoad(actor, a) end
    if a.finished then
        a.finished = nil
        fire(actor, a, "onanimfinished")
    end
    if a.fading then
        if (s.clock - a.fading) * 1000 > FADE_MS then
            a.fading = nil
            a.shown = false
            native.Hide(actor)
        end
        push(actor, a)
    end
    if a.scripts.onupdate then fire(actor, a, "onupdate", elapsed) end
end

function A:GetObjectType() return "ModelSceneActor" end
function A:IsObjectType(kind)
    kind = string.lower(tostring(kind))
    return kind == "modelsceneactor" or kind == "scriptobject" or kind == "object"
end
function A:GetName() return actors[self].name end
function A:GetParent() return actors[self].scene end
function A:GetParentKey() return actors[self].parentKey end
function A:SetParentKey(key, clearOther)
    local a = actors[self]
    if type(key) ~= "string" then error("Usage: self:SetParentKey(parentKey [, clearOtherKeys])", 2) end
    if truthy(clearOther) then self:ClearParentKey() end
    a.scene[key] = self
    a.parentKey = key
end
function A:ClearParentKey()
    local a = actors[self]
    if a.parentKey and a.scene[a.parentKey] == self then a.scene[a.parentKey] = nil end
    a.parentKey = nil
end
function A:GetDebugName()
    local a = actors[self]
    if a.name then return a.name end
    local parent = a.scene.GetDebugName and a.scene:GetDebugName() or named(a.scene)
    return parent .. "." .. (a.parentKey or "")
end

local function script(name, method)
    local key = type(name) == "string" and string.lower(name)
    if not key then error("Usage: self:" .. method .. "(\"type\")", 3) end
    return key, SCRIPTS[key]
end
function A:HasScript(name)
    local _, known = script(name, "HasScript")
    return known == true
end
function A:GetScript(name)
    local key, known = script(name, "GetScript")
    if not known then error(self:GetDebugName() .. " doesn't have a \"" .. name .. "\" script", 2) end
    return actors[self].scripts[key]
end
function A:SetScript(name, f)
    local key, known = script(name, "SetScript")
    if f ~= nil and type(f) ~= "function" then error("Usage: self:SetScript(\"type\", function)", 2) end
    if not known then error(self:GetDebugName() .. " doesn't have a \"" .. name .. "\" script", 2) end
    actors[self].scripts[key] = f
end
function A:HookScript(name, f)
    local key, known = script(name, "HookScript")
    if type(f) ~= "function" then error("Usage: self:HookScript(\"type\", function)", 2) end
    if not known then error(self:GetDebugName() .. " doesn't have a \"" .. name .. "\" script", 2) end
    local scripts = actors[self].scripts
    local before = scripts[key]
    scripts[key] = before and function(...)
        before(unpack(arg))
        return f(unpack(arg))
    end or f
    return true
end

-- The models.
local function byDisplay(self, id)
    local a = actors[self]
    local path, scale = __classicapi_model_file("display", id)
    if not path then return false end
    release(self, a)
    push(self, a)
    __classicapi_actor_file(self, nil)
    native.SetDisplayInfo(self, id)
    a.displayScale = scale
    begin(self, a, path)
    return true
end
function A:SetModelByCreatureDisplayID(id)
    id = int(id, "local success = self:SetModelByCreatureDisplayID(creatureDisplayID [, useActivePlayerCustomizations])")
    return byDisplay(self, id)
end
function A:SetModelByUnitCreatureDisplayID(unit)
    if type(unit) ~= "string" then
        error("Usage: local success = self:SetModelByUnitCreatureDisplayID(unit)", 2)
    end
    local _, guid = UnitExists(unit)
    local id = guid and __classicapi_guid_display(guid)
    return id ~= nil and id ~= 0 and byDisplay(self, id)
end
local function setUnit(self, a, unit, guid)
    if not (UnitExists(unit) and UnitIsVisible(unit)) then return false end
    release(self, a)
    push(self, a)
    __classicapi_actor_file(self, nil)
    native.SetAutoDress(self, a.autoDress)
    native.SetUnit(self, unit)
    a.guid, a.me = guid, UnitIsUnit(unit, "player") and true or false
    if a.me then native.SetSheathed(self, a.sheathed, a.hideWeapons) end
    begin(self, a)
    return true
end
function A:SetModelByUnit(unit, sheathe, dress, hide)
    if type(unit) ~= "string" then
        error("Usage: local success = self:SetModelByUnit(unit [, sheatheWeapons, autoDress, hideWeapons, usePlayerNativeForm, holdBowString, customRaceID])", 2)
    end
    local a = actors[self]
    a.sheathed, a.autoDress, a.hideWeapons = truthy(sheathe), dress == nil or dress ~= false, truthy(hide)
    local _, guid = UnitExists(unit)
    return setUnit(self, a, unit, guid)
end
function A:GetModelUnitGUID() return actors[self].guid end
local function byPath(self, path)
    if string.find(string.lower(path), "%.wmo$") then return false end
    local a = actors[self]
    release(self, a)
    push(self, a)
    __classicapi_actor_file(self, path)
    begin(self, a, path)
    return true
end
function A:SetModelByPath(path)
    if type(path) ~= "string" and type(path) ~= "number" then
        error("Usage: local success = self:SetModelByPath(asset [, useMips])", 2)
    end
    path = tostring(path)
    return path ~= "" and byPath(self, path)
end
function A:SetModelByGameObjectDisplayID(id)
    local path = __classicapi_model_file("object", int(id, "self:SetModelByGameObjectDisplayID(gameObjectDisplayID)"))
    return path ~= nil and byPath(self, path)
end
function A:SetModelBySpellArea(spell, radius, kind)
    local text = "local success = self:SetModelBySpellArea(spellID, radius [, areaType])"
    spell, radius = int(spell, text), num(radius, text)
    if not (radius > 0) then error("Usage: " .. text, 2) end
    kind = kind ~= nil and int(kind, text) or nil
    local path = __classicapi_model_file("area", spell)
    if not path or not byPath(self, path) then return false end
    actors[self].area = true
    -- An area spell (1) or a farsight focus (2) keeps the file's own size.
    if kind ~= 1 and kind ~= 2 then actors[self].areaRadius = radius end
    return true
end
function A:SetModelByCharacterAppearance(look)
    if type(look) ~= "table" then
        error("Usage: local success = self:SetModelByCharacterAppearance(appearance)", 2)
    end
    local function of(key) return math.max(0, tonumber(look[key]) or 0) end
    local id = __classicapi_body_display(of("raceID"), of("sex"), of("skin"), of("face"), of("hairStyle"),
        of("hairColor"), of("facialHair"))
    if not id then return false end
    local a = actors[self]
    release(self, a)
    push(self, a)
    __classicapi_actor_file(self, nil)
    native.SetDisplayInfo(self, id)
    begin(self, a)
    return true
end
function A:SetPlayerModelFromGlues() return false end
function A:ClearModel()
    local a = actors[self]
    release(self, a)
    __classicapi_actor_file(self, nil)
    native.ClearModel(self)
    push(self, a)
    fire(self, a, "onmodelcleared")
end
function A:IsLoaded()
    local a = actors[self]
    return a.model ~= nil and (a.loaded or a.arrived) == true
end
A.IsGeoReady = A.IsLoaded
function A:GetModelPath() return actors[self].path end

-- Its place and look.
function A:SetPosition(x, y, z)
    actors[self].position = vec("self:SetPosition(position)", x, y, z)
    push(self, actors[self])
end
function A:GetPosition() return unpack(actors[self].position) end
local function field(name, key, argument, fix)
    A["Set" .. name] = function(self, v)
        v = num(v, "self:Set" .. name .. "(" .. argument .. ")")
        actors[self][key] = fix and fix(v) or v
        push(self, actors[self])
    end
    A["Get" .. name] = function(self) return actors[self][key] end
end
field("Yaw", "yaw", "yaw")
field("Pitch", "pitch", "pitch")
field("Roll", "roll", "roll")
field("Scale", "scale", "scale", function(v) return v > 0.01 and v or 0.01 end)
field("Alpha", "alpha", "alpha", clamp1)
field("Desaturation", "desaturation", "strength", clamp1)
function A:SetUseCenterForOrigin(x, y, z)
    actors[self].useCenter = { truthy(x), truthy(y), truthy(z) }
    push(self, actors[self])
end
function A:IsUsingCenterForOrigin() return unpack(actors[self].useCenter) end
function A:SetPreferModelCollisionBounds(on)
    actors[self].preferCollision = bool(on, "self:SetPreferModelCollisionBounds(preferCollisionBounds)")
end
function A:IsPreferringModelCollisionBounds() return actors[self].preferCollision end

function A:SetShown(on)
    local a = actors[self]
    a.shown, a.fading = truthy(on), nil
    if a.shown then native.Show(self) else native.Hide(self) end
    push(self, a)
end
function A:Show() self:SetShown(true) end
function A:Hide() self:SetShown(false) end
function A:IsShown() return actors[self].shown end
function A:IsVisible() return actors[self].shown and actors[self].scene:IsVisible() and true or false end
function A:FadeOut()
    local a = actors[self]
    if not a.shown or a.fading then return end
    if not a.model or not a.loaded or a.alpha * a.scene:GetAlpha() < 0.01 then
        self:SetShown(false)
        return
    end
    a.fading = a.sceneState.clock
end
function A:IsFadingOut() return actors[self].fading ~= nil end

local function box(b)
    if b then return b[1], b[2], b[3], b[4], b[5], b[6] end
    return nil, nil, nil, nil, nil, nil
end
local function ready(self, a)
    if a.model and not a.facts and (a.loaded or a.arrived) then a.facts = __classicapi_actor_facts(self) end
    return a
end
function A:GetActiveBoundingBox() return box(activeBox(ready(self, actors[self]))) end
function A:GetMaxBoundingBox()
    local a = ready(self, actors[self])
    return box(a.facts and (a.facts.box or { 0, 0, 0, 0, 0, 0 }))
end

-- Animations.
function A:SetAnimation(id, variation, speed, offset)
    id = tonumber(id)
    if not id then error(self:GetDebugName() .. ":SetAnimation(): Invalid animation type used", 2) end
    local text = "self:SetAnimation(animation [, variation, animSpeed, animOffsetSeconds])"
    speed = speed == nil and 1 or num(speed, text)
    offset = offset == nil and 0 or num(offset, text)
    id = math.mod(trunc(id), 65536)
    if id < 0 then id = id + 65536 end
    if id >= ANIMATION_END then return end
    local a = actors[self]
    a.animation, a.speed, a.offset = id, speed, offset
    a.variation = tonumber(variation) and trunc(tonumber(variation)) or -1
    push(self, a)
    playNow(self, a)
end
function A:GetAnimation() return actors[self].animation end
function A:GetAnimationVariation()
    local v = actors[self].variation
    return v < 0 and v + 4294967296 or v
end
function A:SetAnimationBlendOperation(op)
    local v = tonumber(op) and trunc(tonumber(op))
    if not v or v < 0 or v > 1 then error("Usage: self:SetAnimationBlendOperation(blendOp)", 2) end
    actors[self].blend = v
end
function A:GetAnimationBlendOperation() return actors[self].blend end
function A:SetPaused(on, global)
    on = bool(on, "self:SetPaused(paused [, affectsGlobalPause])")
    local a = actors[self]
    if not a.model then return end
    a.paused = on
    if global == nil or global ~= false then a.globalPaused = on end
    push(self, a)
end
function A:GetPaused() return actors[self].paused, actors[self].globalPaused end
function A:PlayAnimationKit(kit) int(kit, "self:PlayAnimationKit(animationKit [, isLooping])") end
function A:StopAnimationKit() end

-- Visual kits: one that stays through new models, and those put on the model that stands.
function A:SetSpellVisualKit(kit, once)
    kit = kit ~= nil and int(kit, "self:SetSpellVisualKit([spellVisualKitID, oneShot])") or 0
    local a = actors[self]
    a.kit, a.kitOnce = kit, truthy(once)
    if a.model then a.kitSerial = __classicapi_actor_kit(self, a.kitSerial, kit > 0 and kit or 0, a.kitOnce) end
end
function A:GetSpellVisualKit() return actors[self].kit end
function A:ApplySpellVisualKit(kit, once)
    kit = int(kit, "self:ApplySpellVisualKit(spellVisualKitID [, oneShot])")
    if actors[self].model and kit > 0 then __classicapi_actor_kit(self, 0, kit, truthy(once)) end
end
function A:PlaySound(kit)
    kit = int(kit, "self:PlaySound(soundKitID)")
    local played, handle = PlaySound(kit)
    return truthy(played), handle
end
function A:SetPlayAnimationSounds(on) actors[self].sounds = truthy(on) end
function A:GetPlayAnimationSounds() return actors[self].sounds end

-- Hanging one from another.
local function pair(self, other)
    local a, b = actors[self], actors[other]
    if not (a.model and b.model) or a.scene ~= b.scene then return false end
    -- Neither itself nor one that already hangs from it.
    local up = other
    for _ = 1, 64 do
        if up == self then return false end
        up = actors[up].on
        if not up then return true end
    end
    return false
end
local function other(v, text) if type(v) ~= "table" or not actors[v] then error("Usage: " .. text, 3) end return v end
function A:AttachToActor(parent, id)
    local text = "self:AttachToActor(parent, attachmentID)"
    other(parent, text)
    id = int(id, text)
    if not pair(self, parent) then return false end
    actors[self].on, actors[self].onId = parent, id
    push(self, actors[self])
    return true
end
function A:DetachFromActor()
    local a = actors[self]
    local was = a.on ~= nil
    a.on = nil
    push(self, a)
    return was
end
function A:AttachToMount(rider, animation, kit)
    local text = "local success = self:AttachToMount(rider, animation [, spellKitVisualID])"
    other(rider, text)
    animation = int(animation, text)
    if animation < 0 or animation >= ANIMATION_END then error("Usage: " .. text, 2) end
    kit = kit ~= nil and int(kit, text) or 0
    if not pair(rider, self) then return false end
    local r = actors[rider]
    r.on, r.onId = self, 0
    r.animation = animation ~= 0 and animation or 91
    push(rider, r)
    playNow(rider, r)
    rider:SetSpellVisualKit(kit)
    return true
end
function A:DetachFromMount(rider)
    other(rider, "local success = self:DetachFromMount(rider)")
    if not (actors[self].model and actors[rider].model) then return false end
    actors[rider].on = nil
    push(rider, actors[rider])
    return true
end
function A:CalculateMountScale(rider)
    other(rider, "local scale = self:CalculateMountScale(rider)")
    return actors[self].displayScale
end
local function attachment(actor, id)
    local a = ready(actor, actors[actor])
    local rest = a.facts and a.facts.attachments[id]
    if not rest then return end
    if not a.seats then
        a.seats = true
        push(actor, a)
    end
    local x, y, z = __classicapi_actor_seat(actor, id)
    if x then return x, y, z end
    return point(placed(actor, a, 0), rest[1], rest[2], rest[3])
end
function A:GetAttachmentPosition(id)
    return attachment(self, int(id, "self:GetAttachmentPosition(attachmentID)"))
end
-- Where a name hangs: the model's own point (a rider's, on its mount), else above its box.
function A:GetNamePosition()
    local a = actors[self]
    if not a.model or not a.loaded then return end
    local body = a.on or self
    local x, y, z = attachment(body, a.on and 29 or 18)
    if x then return x, y, z end
    local b = actors[body]
    local m, bounds = placed(body, b, 0), b.facts and b.facts.box or { 0, 0, 0, 0, 0, 0 }
    return m[4], m[8], m[12] + b.scale * (bounds[6] - bounds[3]) * 1.25
end

local STANCES = { [6] = 1, [97] = 1, [100] = 1, [102] = 1, [103] = 1, [104] = 1, [115] = 1 }
function A:GetCameraPivotHeight(distance)
    distance = num(distance, "self:GetCameraPivotHeight(distance)")
    local a = ready(self, actors[self])
    local f = a.facts
    if not f then return end
    local base
    if f.attachments[17] then
        base = (f.attachments[17][3] + 7 / 72) * a.scale
    else
        local b = f.collision or { 0, 0, 0, 0, 0, 0 }
        base = (b[6] - b[3]) * a.scale * 0.9
    end
    local stance = STANCES[a.animation] and f.sequences[a.animation] and a.animation or 0
    if distance < 1.8315 and f.sequences[0] and f.sequences[stance] then
        base = base - (f.sequences[0][0][6] - f.sequences[stance][0][6]) * a.scale
    end
    return math.max(5 / 6, math.min(base, 15))
end

-- Dress: the player's own look, through the dressing room; another unit keeps its own.
function A:SetAutoDress(on) actors[self].autoDress = bool(on, "self:SetAutoDress(autoDress)") end
function A:GetAutoDress() return actors[self].autoDress end
function A:SetSheathed(on, hide)
    local a = actors[self]
    a.sheathed, a.hideWeapons = bool(on, "self:SetSheathed(sheathed [, hidden])"), truthy(hide)
    if a.me and a.model then native.SetSheathed(self, a.sheathed, a.hideWeapons) end
end
function A:GetSheathed() return actors[self].sheathed end
function A:SetSheatheState(state)
    self:SetSheathed(int(state, "self:SetSheatheState(state)") == 0, actors[self].hideWeapons)
end
function A:Dress()
    local a = actors[self]
    if not a.guid then return end
    if not a.me then a.hideWeapons = false return end
    if a.model then native.Dress(self) end
end
function A:Undress(weapons)
    if actors[self].me and actors[self].model then
        if weapons == nil or weapons ~= false then
            native.Undress(self)
        else
            for _, slot in ipairs({ 1, 3, 4, 5, 6, 7, 8, 9, 10, 15, 19 }) do native.UndressSlot(self, slot) end
        end
    end
end
function A:UndressSlot(slot)
    slot = int(slot, "self:UndressSlot(inventorySlots)")
    if slot ~= 18 and actors[self].me and actors[self].model then native.UndressSlot(self, slot) end
end
function A:DressPlayerSlot(slot)
    slot = int(slot, "self:DressPlayerSlot(invSlot)")
    local a = actors[self]
    if slot == 18 or not (a.me and a.model) then return end
    local link = GetInventoryItemLink("player", slot)
    if link then native.TryOn(self, link) else native.UndressSlot(self, slot) end
end
function A:TryOn(item, ...)
    local a = actors[self]
    if not a.me or not a.model then return Enum.ItemTryOnReason.NotEquippable end
    return native.TryOn(self, item, unpack(arg))
end
function A:GetItemTransmogInfo(slot)
    slot = int(slot, "local itemTransmogInfo = self:GetItemTransmogInfo(inventorySlots)")
    if not (actors[self].me and actors[self].model) then return end
    local info = native.GetItemTransmogInfo(self, slot)
    if info and info.appearanceID ~= 0 then return info end
end
function A:GetItemTransmogInfoList()
    if actors[self].me and actors[self].model then return native.GetItemTransmogInfoList(self) end
    local list = {}
    for i = 1, 19 do list[i] = CreateItemTransmogInfo and CreateItemTransmogInfo(0, 0, 0) or
        { appearanceID = 0, secondaryAppearanceID = 0, illusionID = 0 } end
    return list
end
function A:SetItemTransmogInfo(info)
    if not (actors[self].me and actors[self].model) then return Enum.ItemTryOnReason.NotEquippable end
    return native.SetItemTransmogInfo(self, info)
end
for _, name in ipairs({ "IsSlotAllowed", "IsSlotVisible" }) do
    local n = name
    A[n] = function(self, slot)
        slot = int(slot, "self:" .. n .. "(inventorySlots)")
        return actors[self].guid ~= nil and actors[self].loaded == true and native[n](self, slot) or false
    end
end
function A:SetHeldItem(slot) int(slot, "self:SetHeldItem(inventorySlot [, itemDisplayID, itemClass, itemSubclass, inventoryType, sheatheType])") end
function A:SetSheathedCategory(slot, category)
    local text = "self:SetSheathedCategory(inventorySlots, category)"
    int(slot, text)
    category = num(category, text)
    if category < 0 or category > 3 or category ~= trunc(category) then error("Usage: " .. text, 2) end
end
function A:UseUnitSheatheCategory(on) bool(on, "self:UseUnitSheatheCategory(useCategory)") end
function A:ResetNextHandSlot() end
for _, name in ipairs({ "UseTransmogSkin", "UseTransmogChoices", "ObeyHideInTransmogFlag" }) do
    local key = "flag" .. name
    local text = "self:Set" .. name .. "(value)"
    A["Set" .. name] = function(self, on) actors[self][key] = bool(on, text) end
    A["Get" .. name] = function(self) return actors[self][key] == true end
end

-- Marks: the highlight shows; the rest is kept and answered.
function A:SetHighlight(kind, on)
    if kind ~= "target" and kind ~= "mouseover" then
        error('Usage: self:SetHighlight("target" or "mouseover", highlighted)', 2)
    end
    actors[self].lit[kind] = truthy(on) or nil
    push(self, actors[self])
end
function A:IsHighlighted(kind)
    if kind == "target" or kind == "mouseover" then return actors[self].lit[kind] == true end
    return next(actors[self].lit) ~= nil
end
function A:SetShadowShown(on) actors[self].shadow = truthy(on) end
function A:IsShadowShown() return actors[self].shadow end
function A:SetSelectionCircle(r, g, b, alpha)
    local v = vec("self:SetSelectionCircle(colorR, colorG, colorB [, a])", r, g, b)
    actors[self].circle = { byte(v[1]) / 255, byte(v[2]) / 255, byte(v[3]) / 255, byte(tonumber(alpha) or 1) / 255 }
end
function A:ClearSelectionCircle() actors[self].circle = nil end
function A:GetSelectionCircle() if actors[self].circle then return unpack(actors[self].circle) end end
function A:SetGroundReticle(radius, valid)
    radius = tonumber(radius)
    if not radius or radius < 0 then error("Usage: self:SetGroundReticle(radius [, valid])", 2) end
    actors[self].reticle = { radius, valid == nil or valid ~= false }
end
function A:ClearGroundReticle() actors[self].reticle = nil end
function A:GetGroundReticle() if actors[self].reticle then return unpack(actors[self].reticle) end end
function A:SetNameText(text, r, g, b)
    local use = "self:SetNameText(text [, colorR, colorG, colorB])"
    if type(text) ~= "string" and type(text) ~= "number" then error("Usage: " .. use, 2) end
    local v = tonumber(r) and vec(use, r, g, b) or { 1, 1, 1 }
    text = tostring(text)
    actors[self].nameText = text ~= "" and { text, byte(v[1]) / 255, byte(v[2]) / 255, byte(v[3]) / 255 } or nil
end
function A:ClearNameText() actors[self].nameText = nil end
function A:GetNameText() if actors[self].nameText then return unpack(actors[self].nameText) end end
function A:SetPortraitTexture(texture)
    if type(texture) ~= "table" or not texture.SetTexture then
        error("Usage: self:SetPortraitTexture(texture)", 2)
    end
    local a = actors[self]
    if a.guid and UnitExists and SetPortraitTexture then
        local units = __classicapi_unit_tokens(a.guid)
        if units and units[1] then SetPortraitTexture(texture, units[1]) end
    end
end

-- The replay stage's body: without a world to stand on it does not move.
for _, name in ipairs({ "SetGameObjectState", "PlaySwing", "SetCreatureID", "SetAttacking", "SetMoving",
    "PlayWoundAnimation", "PlayParryAnimation", "PlaySpellVisual", "PlaySpellVisualAtPoint", "StopSpellVisual",
    "AddAuraVisual", "RemoveAuraVisual", "PlayLevelUpEffect", "SetMovementEnabled", "StartMovingForward",
    "StartMovingBackward", "StopMoving", "StartStrafingLeft", "StartStrafingRight", "StopStrafing",
    "StartTurningLeft", "StartTurningRight", "StopTurning", "Jump", "StartPitchingUp", "StartPitchingDown",
    "StopPitching", "MoveTo", "KnockBack", "SetWalking", "SetMovementSpeed" }) do
    A[name] = function() end
end
for _, name in ipairs({ "IsMovementEnabled", "IsFalling", "IsSwimming", "IsWalking" }) do
    A[name] = function() return false end
end
function A:GetMovementSpeed() end

-- ── Making them ─────────────────────────────────────────────────────────────────────────────

local function attr(node, name)
    local v = node.attrs[string.lower(name)]
    if v ~= nil and v ~= "" then return v end
end
local function childOf(node, tag)
    for _, c in ipairs(node.children) do
        if string.lower(c.tag) == string.lower(tag) then return c end
    end
end
local function floatOf(node, name) return tonumber(attr(node, name) or "") end

local function inheritedFrom(node)
    local list = {}
    for name in string.gfind(attr(node, "inherits") or "", "[^,%s]+") do insert(list, name) end
    return list
end

local ARGS = { onupdate = "self, elapsed", onspellvisualimpact = "self, spellID, target, castID" }
local function loadActor(actor, node, depth)
    if depth > 32 then return end
    for _, name in ipairs(inheritedFrom(node)) do
        local base = __classicapi_template(name)
        if base then loadActor(actor, base, depth + 1) end
    end
    for name in string.gfind((attr(node, "mixin") or "") .. " " .. (attr(node, "secureMixin") or ""), "[^,%s]+") do
        local mixin = getglobal(name)
        if type(mixin) == "table" then for k, v in pairs(mixin) do actor[k] = v end end
    end
    local values = childOf(node, "KeyValues")
    for _, kv in ipairs(values and values.children or {}) do
        local key, value, kind = attr(kv, "key"), kv.attrs.value, string.lower(attr(kv, "type") or "string")
        if key and value then
            if kind == "number" then value = tonumber(value)
            elseif kind == "boolean" then value = string.find(string.lower(value), "^%s*[ty1-9]") ~= nil
            elseif kind == "global" then value = getglobal(value) end
            if string.lower(attr(kv, "keyType") or "") == "number" then key = tonumber(key) end
            if key then actor[key] = value end
        end
    end
    local scripts = childOf(node, "Scripts")
    for _, s in ipairs(scripts and scripts.children or {}) do
        local key = string.lower(s.tag)
        if SCRIPTS[key] then
            local f
            if attr(s, "method") then
                -- Looked up as it runs, so a mixin put on later counts.
                local method = attr(s, "method")
                f = function(self, ...) if self[method] then return self[method](self, unpack(arg)) end end
            elseif attr(s, "function") then
                f = getglobal(attr(s, "function"))
            elseif s.text and s.text ~= "" then
                local chunk, err = loadstring("return function(" .. (ARGS[key] or "self") .. ") " .. s.text .. "\nend",
                    "*" .. actor:GetDebugName() .. ":" .. s.tag)
                if chunk then f = chunk() else report(err) end
            end
            local how, before = string.lower(attr(s, "inherit") or ""), actors[actor].scripts[key]
            if f and before and (how == "prepend" or how == "append") then
                local first, second = f, before
                if how == "append" then first, second = before, f end
                f = function(...) first(unpack(arg)) return second(unpack(arg)) end
            end
            actors[actor].scripts[key] = f
        end
    end
end

-- The attributes that count are the named template's own.
local function loadNode(actor, a, node)
    if attr(node, "parentKey") then actor:SetParentKey(attr(node, "parentKey")) end
    local array = attr(node, "parentArray")
    if array then
        a.scene[array] = a.scene[array] or {}
        insert(a.scene[array], actor)
    end
    if attr(node, "file") then actor:SetModelByPath(attr(node, "file")) end
    if floatOf(node, "scale") then actor:SetScale(floatOf(node, "scale")) end
    if floatOf(node, "alpha") then actor:SetAlpha(floatOf(node, "alpha")) end
    if floatOf(node, "desaturation") then actor:SetDesaturation(floatOf(node, "desaturation")) end
    fire(actor, a, "onload")
end

local function recursive(name)
    local seen = {}
    local function walk(n)
        if seen[n] then return true end
        seen[n] = true
        local node = __classicapi_template(n)
        for _, base in ipairs(node and inheritedFrom(node) or {}) do if walk(base) then return true end end
        seen[n] = nil
    end
    return walk(name)
end

local makePane = CreateFrame
function S:CreateActor(name, template)
    local node
    if type(template) == "string" then
        node = __classicapi_template(template)
        local problem = not node and "Couldn't find inherited node" or recursive(template) and "Recursively inherited node"
        if problem then error(named(self) .. ":CreateActor(): " .. problem .. ' "' .. template .. '"', 2) end
    end
    local actor = makePane("DressUpModel", nil, self)
    local s = scenes[self]
    local a = {
        scene = self, sceneState = s, name = type(name) == "string" and name or nil, shown = true, path = "",
        position = { 0, 0, 0 }, yaw = 0, pitch = 0, roll = 0, scale = 1, alpha = 1, desaturation = 0,
        useCenter = { false, false, false }, centre = { 0, 0, 0 }, animation = 0, variation = -1, speed = 1,
        offset = 0, blend = 1, kit = 0, kitSerial = 0, paused = false, globalPaused = false, seats = false,
        displayScale = 1, lit = {}, scripts = {}, autoDress = true, sheathed = false, hideWeapons = false,
        preferCollision = false, shadow = false, sounds = false,
    }
    actors[actor] = a
    for k, f in pairs(A) do actor[k] = f end
    if a.name and getglobal(a.name) == nil then setglobal(a.name, actor) end
    push(actor, a)
    insert(s.actors, actor)
    if node then
        loadActor(actor, node, 0)
        loadNode(actor, a, node)
    end
    return actor
end
function S:GetNumActors() return getn(scenes[self].actors) end
function S:GetActorAtIndex(index)
    index = tonumber(index)
    if not index then error(named(self) .. ":GetActorAtIndex(): Invalid index passed", 2) end
    return scenes[self].actors[trunc(index)]
end
function S:TakeActor(actor)
    local a = type(actor) == "table" and actors[actor]
    if not a or a.scene == self then return end
    local old = a.sceneState
    actor:ClearModel()
    for i, other in ipairs(old.actors) do
        if other == actor then remove(old.actors, i) break end
    end
    if old.listener == actor then old.listener = nil end
    if old.hovered == actor then old.hovered = nil end
    a.scene, a.sceneState = self, scenes[self]
    if a.fading then a.fading = a.sceneState.clock end
    native.SetParent(actor, self)
    insert(scenes[self].actors, actor)
    push(actor, a)
end

local function setup(frame)
    if not driver then
        local f = makePane("DressUpModel")
        f:Hide()
        local methods = getmetatable(f).__index
        for _, name in ipairs({ "Show", "Hide", "SetParent", "ClearModel", "SetUnit", "SetDisplayInfo", "SetAutoDress",
            "SetSheathed", "Dress", "Undress", "UndressSlot", "TryOn", "GetItemTransmogInfo",
            "GetItemTransmogInfoList", "SetItemTransmogInfo", "IsSlotAllowed", "IsSlotVisible" }) do
            native[name] = methods[name]
        end
        driver = makePane("Frame")
        driver:SetScript("OnUpdate", tick)
    end
    local forward, right, up = orientation(0, 0, 0)
    local s = {
        actors = {}, timers = {}, clock = 0, eye = { 0, 0, 0 }, forward = forward, right = right, up = up,
        fov = 0.9424778, near = 0.2, far = 100, insets = { 0, 0, 0, 0 }, shift = { 0, 0 }, layer = "ARTWORK",
        lightType = 0, lightVisible = true, lightDirection = { 0, 1, 0 }, lightPosition = { 0, 0, 0 },
        ambient = { 178 / 255, 178 / 255, 178 / 255 }, diffuse = { 204 / 255, 204 / 255, 163 / 255 },
        fogColor = { 255, 255, 255 }, fogNear = 1e7, fogFar = 1e8, overlap = false, worldSounds = false,
    }
    scenes[frame] = s
    for k, f in pairs(S) do frame[k] = f end
    pushCamera(frame, s)
    pushLight(frame, s)
    pushFog(frame, s)
end

function CreateFrame(kind, ...)
    if type(kind) == "string" and string.lower(kind) == "modelscene" then
        local name, parent, template, id = arg[1], arg[2], arg[3], arg[4]
        local frame = makePane("PlayerModel", name, parent)
        setup(frame)
        if id and frame.SetID then frame:SetID(id) end
        if type(template) == "string" and template ~= "" then
            __classicapi_apply_template(frame, "PlayerModel", template)
        end
        return frame
    end
    return makePane(kind, unpack(arg))
end
