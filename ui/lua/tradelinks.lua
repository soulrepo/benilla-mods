-- Profession links (tradeskill/Link.cpp Open): the linker's race and class come with the server's
-- name answer, so a linker the client does not hold is asked for and the link opens on the answer.
-- As in the DLL each click opens once; an answer that the player does not exist drops the link.
local waiting = {}
local frame = CreateFrame("Frame")
frame:RegisterEvent("PLAYER_DATA_LOAD_RESULT")
frame:SetScript("OnEvent", function()
    local guid, ok = arg1, arg2
    local links = waiting[guid]
    if not links then return end
    waiting[guid] = nil
    if not ok then return end
    for i = 1, table.getn(links) do __classicapi_trade_link(links[i]) end
end)

function __classicapi_open_trade_link(data)
    local guid = __classicapi_trade_link(data)
    if not guid then return end
    waiting[guid] = waiting[guid] or {}
    table.insert(waiting[guid], data)
    C_PlayerInfo.RequestLoadPlayerDataByGUID(guid)
end
