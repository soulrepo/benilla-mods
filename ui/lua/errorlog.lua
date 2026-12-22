-- Every Lua error the UI raises, appended to benilla-config/Logs/lua-errors.log with its stack,
-- and counted when it repeats. It sits in front of whatever error handler is installed, including
-- ones set later through seterrorhandler, and always passes the error on.

local seen = {}

local function record(message)
    message = tostring(message)
    local n = (seen[message] or 0) + 1
    seen[message] = n
    local stack = ""
    if debugstack then
        local ok, s = pcall(debugstack, 3)
        if ok and s then stack = s end
    end
    __errorlog_write(message, stack, n)
end

-- The client's slot holds `catch`, which logs and passes the error to `held`, the handler that was
-- set. geterrorhandler answers `held`, so a handler saved and set again is not logged twice.
local stock_set, stock_get = seterrorhandler, geterrorhandler
local held

local function catch(message)
    pcall(record, message)
    return held(message)
end

local function hold()
    held = stock_get()
    if type(held) == "function" then stock_set(catch) end
end

if stock_set and stock_get then
    function seterrorhandler(...)
        stock_set(...)
        hold()
    end
    function geterrorhandler()
        local handler = stock_get()
        if handler == catch then return held end
        return handler
    end
    hold()
end
