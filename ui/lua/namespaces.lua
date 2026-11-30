-- The later clients' namespace tables, made before the files that fill them, and small globals
-- grom's helper files assume. Lua 5.0.
for _, name in ipairs({ "C_Item", "C_Container", "C_ClassColor", "C_PlayerInfo", "C_ActionBar",
    "PlayerUtil", "C_Spell", "C_UnitAuras", "C_NamePlate", "C_LossOfControl", "C_AddOns",
    "C_CVar", "C_ChatInfo", "C_QuestLog", "C_SpellBook", "C_Texture", "C_Sound" }) do
    if getglobal(name) == nil then setglobal(name, {}) end
end

function IsInRaid() return (GetNumRaidMembers() or 0) > 0 end
function IsInGroup() return IsInRaid() or (GetNumPartyMembers() or 0) > 0 end

function RunNextFrame(f) C_Timer.After(0, f) end

-- GetPhysicalScreenSize() -> the window's pixel size, from gxResolution ("2560x1440").
function GetPhysicalScreenSize()
    local res = GetCVar and GetCVar("gxResolution") or ""
    local _, _, w, h = string.find(res or "", "(%d+)x(%d+)")
    if w then return tonumber(w), tonumber(h) end
    return 1024, 768
end

-- Later clients' GlobalStrings the addons print.
RELOADUI = RELOADUI or "Reload UI"
