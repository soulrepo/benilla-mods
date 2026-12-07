-- UnitXP(command, ...) as UnitXP_SP3's dllmain.cpp answers it (upstream at v89 and after): the
-- mod's defaults, its bounds, how many values each command gives, nil for a subcommand it does not
-- know. The world's commands (distances, sight, targeting) are in world.lua.

local function count(...) return arg.n end
local function near(a, b) return type(a) == "number" and math.abs(a - b) < 1e-4 end
local HALF_PI, PI = math.pi / 2, math.pi

-- First: the switches are read at their defaults, before anything sets them.
test("switches: one boolean each, at the mod's defaults", { function()
    local defaults = {
        modernNameplateDistance = true, hideCritterNameplate = true, prioritizeTargetNameplate = false,
        prioritizeMarkedNameplate = false, nameplateCombatFilter = false,
        showInCombatNameplatesNearPlayer = false, cameraFollowTarget = false,
        cameraOrganicSmooth = true, cameraPinHeight = false, hideEXPtext = false,
    }
    for name, default in pairs(defaults) do
        check_eq(name .. " at its default", UnitXP(name, "query"), default)
        check_eq(name .. " gives one value", count(UnitXP(name, "query")), 1)
        check_eq(name .. " enable", UnitXP(name, "enable"), true)
        check_eq(name .. " disable", UnitXP(name, "disable"), false)
        UnitXP(name, default and "enable" or "disable")
    end
end })

test("nop, version, and the stock UnitXP under it", { function()
    check_eq("nop", UnitXP("nop", "nop"), true)
    local stamp = UnitXP("version", "coffTimeDateStamp")
    check("coffTimeDateStamp is a time stamp", type(stamp) == "number" and stamp > 1.5e9, stamp)
    check_eq("additionalInformation names the port", UnitXP("version", "additionalInformation"), "benilla port")
    -- gameLocale: the client's locale index, the row of GetLocale's name.
    local LOCALES = { "enUS", "koKR", "frFR", "deDE", "zhCN", "zhTW", "esES", "xxYY" }
    local index = UnitXP("gameLocale", "query")
    check("gameLocale is GetLocale's index", type(index) == "number" and LOCALES[index + 1] == GetLocale(),
        { index, GetLocale() })
    -- A first argument that is no command is the stock UnitXP(unit), extra arguments or not.
    check("UnitXP(player) is the experience", type(UnitXP("player")) == "number", UnitXP("player"))
    check_eq("UnitXP(player, x) too", UnitXP("player", "x"), UnitXP("player"))
end })

test("combatTextSP3: the value set and whether the mod draws", { function()
    check_eq("an unknown subcommand", UnitXP("combatTextSP3", "query"), nil)
    check_eq("enable gives two values", count(UnitXP("combatTextSP3", "enable")), 2)
    check_eq("enable", (UnitXP("combatTextSP3", "enable")), true)
    check_eq("disable", (UnitXP("combatTextSP3", "disable")), false)
    check_eq("setFontSize floors at 10", (UnitXP("combatTextSP3", "setFontSize", 5)), 10)
    check_eq("setFontSize caps at 100", (UnitXP("combatTextSP3", "setFontSize", 200)), 100)
    check_eq("setFontSize", (UnitXP("combatTextSP3", "setFontSize", 36)), 36)
    check_eq("setNameplateHeight floors at 0", (UnitXP("combatTextSP3", "setNameplateHeight", -1)), 0)
    check_eq("setNameplateHeight caps at 256", (UnitXP("combatTextSP3", "setNameplateHeight", 300)), 256)
    check_eq("setFontName", (UnitXP("combatTextSP3", "setFontName", "Arial")), "Arial")
    check("debugText is text", type((UnitXP("combatTextSP3", "debugText"))) == "string")
    check("addCombatText answers whether the mod draws",
        type(UnitXP("addCombatText", "up", "test", 1, 1, 1)) == "boolean")
end })

test("FPScap and backgroundFPScap: 0 for none, at most 500", { function()
    for _, name in ipairs({ "FPScap", "backgroundFPScap" }) do
        check_eq(name .. " at its default", UnitXP(name, "query"), 0)
        check_eq(name .. " 60", UnitXP(name, 60), 60)
        check_eq(name .. " a non-number keeps it", UnitXP(name, "query"), 60)
        check_eq(name .. " 7", UnitXP(name, 7), 7)
        check_eq(name .. " caps at 500", UnitXP(name, 1000), 500)
        check_eq(name .. " below 1 is none", UnitXP(name, 0.5), 0)
    end
end })

test("camera numbers: clamped, and cameraHeight is cameraVerticalDisplacement", { function()
    for _, name in ipairs({ "cameraHeight", "cameraVerticalDisplacement", "cameraHorizontalDisplacement", "cameraPitch" }) do
        check_eq(name .. " at its default", UnitXP(name, "query"), 0)
    end
    check_eq("cameraHeight caps at 4", UnitXP("cameraHeight", "set", 10), 4)
    check_eq("cameraVerticalDisplacement reads it", UnitXP("cameraVerticalDisplacement", "query"), 4)
    check_eq("cameraVerticalDisplacement floors at -1", UnitXP("cameraVerticalDisplacement", "set", -2), -1)
    check_eq("cameraHeight floors at 0", UnitXP("cameraHeight", "set", -2), 0)
    check_eq("cameraHorizontalDisplacement caps at 4", UnitXP("cameraHorizontalDisplacement", "set", 9), 4)
    check_eq("cameraHorizontalDisplacement floors at -4", UnitXP("cameraHorizontalDisplacement", "set", -9), -4)
    check("cameraPitch caps at 0.3", near(UnitXP("cameraPitch", "set", 1), 0.3), UnitXP("cameraPitch", "query"))
    check_eq("cameraPitch floors at 0", UnitXP("cameraPitch", "set", -1), 0)
    check_eq("set without a number keeps it", UnitXP("cameraPitch", "set", "x"), 0)
    UnitXP("cameraHorizontalDisplacement", "set", 0)
end })

test("weatherAlwaysClear: rain, snow and sandstorm", { function()
    local function shown() return { UnitXP("weatherAlwaysClear", "query") } end
    local function same(a, b) return a[1] == b[1] and a[2] == b[2] and a[3] == b[3] end
    check("all shown by default", same(shown(), { true, true, true }), shown())
    check_eq("disableRain", UnitXP("weatherAlwaysClear", "disableRain"), false)
    check("rain cleared", same(shown(), { false, true, true }), shown())
    check_eq("enable", UnitXP("weatherAlwaysClear", "enable"), true)
    check("all cleared", same(shown(), { false, false, false }), shown())
    check_eq("enableSnow", UnitXP("weatherAlwaysClear", "enableSnow"), true)
    check("snow shown", same(shown(), { false, true, false }), shown())
    check_eq("disable", UnitXP("weatherAlwaysClear", "disable"), false)
    check("all shown again", same(shown(), { true, true, true }), shown())
end })

test("targeting settings: farRange, rangeCone, the combat filter", { function()
    check_eq("farRange default", UnitXP("target", "farRange"), 41)
    check_eq("farRange 30", UnitXP("target", "farRange", 30), 30)
    check_eq("farRange above 60 is refused", UnitXP("target", "farRange", 70), 30)
    check_eq("farRange 25 is refused", UnitXP("target", "farRange", 25), 30)
    UnitXP("target", "farRange", 41)
    check("rangeCone default 2.2", near(UnitXP("target", "rangeCone"), 2.2), UnitXP("target", "rangeCone"))
    check("rangeCone below 2 is refused", near(UnitXP("target", "rangeCone", 1.5), 2.2))
    check_eq("rangeCone 3", UnitXP("target", "rangeCone", 3), 3)
    UnitXP("target", "rangeCone", 2.2)
    check_eq("disableInCombatFilter", UnitXP("target", "disableInCombatFilter"), false)
    check_eq("enableInCombatFilter", UnitXP("target", "enableInCombatFilter"), true)
    check_eq("an unknown mode", UnitXP("target", "noSuchMode"), nil)
end })

test("behindThreshold: a quarter turn by default, 0 to pi", { function()
    check("default", near(UnitXP("behindThreshold", "query"), HALF_PI), UnitXP("behindThreshold", "query"))
    check("caps at pi", near(UnitXP("behindThreshold", "set", 4), PI), UnitXP("behindThreshold", "query"))
    check_eq("floors at 0", UnitXP("behindThreshold", "set", -1), 0)
    UnitXP("behindThreshold", "set", HALF_PI)
end })

test("onEvent, notify and screenshot", { function()
    for _, e in ipairs({ "PLAYER_REGEN_ENABLED", "PLAYER_REGEN_DISABLED" }) do
        check_eq("onEvent " .. e, UnitXP("onEvent", e), true)
    end
    check_eq("onEvent of another event", UnitXP("onEvent", "UNIT_HEALTH"), nil)
    check_eq("notify taskbarIcon", UnitXP("notify", "taskbarIcon"), true)
    check_eq("notify of something else", UnitXP("notify", "query"), nil)
    check_eq("screenshot perfect: png", UnitXP("screenshot", "perfect"), 1)
    check_eq("screenshot otherwise: jpg", UnitXP("screenshot", "fast"), 0)
end })

-- The timer calls a global function by name with the timer's id.
UXT = { once = {}, ticks = 0 }
function UXT_once(id) table.insert(UXT.once, id) end
function UXT_tick() UXT.ticks = UXT.ticks + 1 end

test("timer: arm, the callbacks, disarm, size", {
    function(c)
        check_eq("size with none", UnitXP("timer", "size"), 0)
        c.once = UnitXP("timer", "arm", 100, 0, "UXT_once")
        check("arm answers an id", type(c.once) == "number" and c.once >= 1, c.once)
        check_eq("size", UnitXP("timer", "size"), 1)
        check_eq("not yet", table.getn(UXT.once), 0)
        return 0.5
    end,
    function(c)
        check("the one-shot ran once, with its id", table.getn(UXT.once) == 1 and UXT.once[1] == c.once, UXT.once)
        check_eq("and is gone", UnitXP("timer", "size"), 0)
        check_eq("disarm of a gone timer", UnitXP("timer", "disarm", c.once), false)
        c.tick = UnitXP("timer", "arm", 50, 100, "UXT_tick")
        check_eq("ids count up", c.tick, c.once + 1)
        return 0.6
    end,
    function(c)
        check("the periodic one ran every 100 ms", UXT.ticks >= 4 and UXT.ticks <= 7, UXT.ticks)
        check_eq("disarm", UnitXP("timer", "disarm", c.tick), true)
        check_eq("size after", UnitXP("timer", "size"), 0)
        c.ticks = UXT.ticks
        return 0.3
    end,
    function(c) check_eq("no tick after disarm", UXT.ticks, c.ticks) end,
})
