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

local function wrap(handler)
    if type(handler) ~= "function" then return handler end
    return function(message)
        pcall(record, message)
        return handler(message)
    end
end

local stock_set = seterrorhandler
if stock_set then
    function seterrorhandler(handler)
        return stock_set(wrap(handler))
    end
    if geterrorhandler then
        local current = geterrorhandler()
        if current then stock_set(wrap(current)) end
    end
end
