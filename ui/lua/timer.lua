-- C_Timer (After, NewTimer, NewTicker) over one hidden frame's OnUpdate and GetTime().
-- Written in Lua 5.0, the client's dialect: no `#`, no `...` in a function body.
C_Timer = C_Timer or {}

local pending = {}
local count = 0
local pool = {}
local poolLen = 0
local nextFireAt = 1e30

local function recycle(t)
    t.callback = nil
    t.handle = nil
    if poolLen < 64 then
        poolLen = poolLen + 1
        pool[poolLen] = t
    end
end
local driver -- made on the first arm: this file runs before any frame exists
local tick
-- The pass running now, and each timer's pass of birth: a timer armed by a callback waits for
-- the next frame, as C_Timer.After(0, f) does in the later clients, so a callback that arms
-- itself again (pfUI's RunNextFrame retrying LootSlot) runs once a frame instead of forever.
local pass, ticking = 0, nil

local function onError(err)
    local handler = geterrorhandler and geterrorhandler()
    if handler then handler(err) end
end

local curCb, curHandle
local function runCurrent()
    curCb(curHandle)
end
local timed = __classicapi_timed
if timed then
    runCurrent = function() timed("C_Timer", curCb, curHandle) end
end

local function runProtected() xpcall(runCurrent, onError) end

local function arm(seconds, callback, iterations)
    if type(callback) ~= "function" then
        error("Usage: C_Timer.After(seconds, callback)", 3)
    end
    local interval = math.max(tonumber(seconds) or 0, 0)
    local fireAt = GetTime() + interval
    local t
    if poolLen > 0 then
        t = pool[poolLen]
        pool[poolLen] = nil
        poolLen = poolLen - 1
        t.fireAt = fireAt
        t.interval = interval
        t.callback = callback
        t.left = iterations
        t.born = ticking
        t.cancelled = nil
        t.handle = nil
    else
        t = {
            fireAt = fireAt,
            interval = interval,
            callback = callback,
            left = iterations,
            born = ticking,
        }
    end
    t.owner = __classicapi_prof_owner and __classicapi_prof_owner() or 0
    count = count + 1
    pending[count] = t
    if fireAt < nextFireAt then
        nextFireAt = fireAt
    end
    if not driver then
        driver = CreateFrame("Frame")
        driver:SetScript("OnUpdate", tick)
    end
    driver:Show()
    return t
end

local Handle = {}
Handle.__index = Handle
function Handle:Cancel()
    self._t.cancelled = true
end
function Handle:IsCancelled() return self._t.cancelled == true end

tick = function()
    if count == 0 then
        driver:Hide()
        return
    end
    local now = GetTime()
    if now < nextFireAt then
        return
    end
    local soonest = 1e30
    pass = pass + 1
    ticking = pass
    local i = 1
    while i <= count do
        local t = pending[i]
        if t.born == pass then
            if t.fireAt < soonest then soonest = t.fireAt end
            i = i + 1
        elseif t.cancelled then
            pending[i] = pending[count]
            pending[count] = nil
            count = count - 1
            recycle(t)
        elseif now >= t.fireAt then
            -- the error handler runs where the callback failed, so it sees the callback's stack
            local prevCb, prevH = curCb, curHandle
            curCb, curHandle = t.callback, t.handle
            if t.owner ~= 0 then
                __classicapi_prof_run(t.owner, runProtected)
            else
                xpcall(runCurrent, onError)
            end
            curCb, curHandle = prevCb, prevH
            if t.left then t.left = t.left - 1 end
            if t.cancelled or (t.left and t.left <= 0) or not t.handle then
                pending[i] = pending[count]
                pending[count] = nil
                count = count - 1
                recycle(t)
            else
                local nxt = now + t.interval
                t.fireAt = nxt
                if nxt < soonest then soonest = nxt end
                i = i + 1
            end
        else
            if t.fireAt < soonest then soonest = t.fireAt end
            i = i + 1
        end
    end
    ticking = nil
    nextFireAt = soonest
    if count == 0 then driver:Hide() end
end

function C_Timer.After(seconds, callback)
    arm(seconds, callback, nil)
end

function C_Timer.NewTimer(seconds, callback)
    local t = arm(seconds, callback, 1)
    t.handle = setmetatable({ _t = t }, Handle)
    return t.handle
end

function C_Timer.NewTicker(seconds, callback, iterations)
    local t = arm(seconds, callback, tonumber(iterations))
    t.handle = setmetatable({ _t = t }, Handle)
    return t.handle
end
