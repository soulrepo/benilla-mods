-- C_Timer (After, NewTimer, NewTicker) over one hidden frame's OnUpdate and GetTime().
-- Written in Lua 5.0, the client's dialect: no `#`, no `...` in a function body.
C_Timer = C_Timer or {}

local pending = {}
local driver -- made on the first arm: this file runs before any frame exists
local tick

local function arm(seconds, callback, iterations)
    if type(callback) ~= "function" then
        error("Usage: C_Timer.After(seconds, callback)", 3)
    end
    local t = {
        fireAt = GetTime() + math.max(tonumber(seconds) or 0, 0),
        interval = math.max(tonumber(seconds) or 0, 0),
        callback = callback,
        left = iterations,
    }
    table.insert(pending, t)
    if not driver then
        driver = CreateFrame("Frame")
        driver:SetScript("OnUpdate", tick)
    end
    driver:Show()
    return t
end

local Handle = {}
Handle.__index = Handle
function Handle:Cancel() self._t.cancelled = true end
function Handle:IsCancelled() return self._t.cancelled == true end

tick = function()
    local now = GetTime()
    local i = 1
    while i <= table.getn(pending) do
        local t = pending[i]
        if t.cancelled then
            table.remove(pending, i)
        elseif now >= t.fireAt then
            -- the error handler runs where the callback failed, so it sees the callback's stack
            local cb, h = t.callback, t.handle
            xpcall(function() cb(h) end, function(err)
                local handler = geterrorhandler and geterrorhandler()
                if handler then handler(err) end
            end)
            if t.left then t.left = t.left - 1 end
            if t.cancelled or (t.left and t.left <= 0) or not t.handle then
                table.remove(pending, i)
            else
                t.fireAt = now + t.interval
                i = i + 1
            end
        else
            i = i + 1
        end
    end
    if table.getn(pending) == 0 then driver:Hide() end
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
