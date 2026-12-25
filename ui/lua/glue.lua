-- The login screens' functions (login/Credentials.cpp, glue/Session.cpp).
--
-- Nothing is remembered: the DLL keeps the password's hash, which logs in as well as the password
-- does, in the Windows vault. This port has no such vault, so there are no cached credentials.
C_Login = C_Login or {}
C_Login.Login = function(account, box)
    if (type(account) ~= "string" and type(account) ~= "number") or type(box) ~= "table"
        or not box.GetText or not box.SetText then
        error('Usage: C_Login.Login("accountName", AccountLoginPasswordEdit)', 2)
    end
    local password = box:GetText() or ""
    box:SetText("")
    DefaultServerLogin(account, password)
end
local function account(name, text)
    if type(name) ~= "string" and type(name) ~= "number" then error("Usage: " .. text, 3) end
end
C_Login.CachedLogin = function(name) account(name, 'C_Login.CachedLogin("accountName")') end
C_Login.GetCachedCredentials = function() return {} end
C_Login.GetLastLoginTime = function(name)
    account(name, 'C_Login.GetLastLoginTime("accountName")')
    return nil
end
C_Login.DeleteCachedCredentials = function(name)
    account(name, 'C_Login.DeleteCachedCredentials("accountName")')
end

C_Glue = C_Glue or {}
C_Glue.IsOnGlueScreen = function() return true end
