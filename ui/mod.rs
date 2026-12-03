//! SuperWoW (<https://github.com/balakethelock/SuperWoW>): its detection globals and the
//! functions it adds. Ported from grom's benilla-octo `script/compat/superwow.rs`, onto current
//! upstream benilla's script host.

use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Value};

use crate::script::Model;

/// One `Spell.dbc` row as `SpellInfo` answers it.
pub struct SpellRow {
    pub name: String,
    /// The rank text, empty for a rankless spell (as 1.12's `GetSpellName` answers there).
    pub rank: String,
    pub icon: Option<String>,
    /// The `SpellRange.dbc` row's min and max, unmodified.
    pub range: Option<(f32, f32)>,
}

/// Where `ImportFile`/`ExportFile` read and write: `<benilla-config>/Imports`, set by the app
/// half at startup. SuperWoW uses the install's `Imports` folder; benilla never writes there.
static IMPORTS_DIR: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Seat the Imports folder (`app/mod.rs`).
pub fn set_imports_dir(dir: std::path::PathBuf) {
    let _ = IMPORTS_DIR.set(dir);
}

/// `<Imports>/<name>.txt` for a plain file name, `None` for one that tries to leave the folder.
fn import_path(name: &str) -> Option<std::path::PathBuf> {
    let ok = !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && !name.starts_with('.');
    let dir = IMPORTS_DIR.get()?;
    ok.then(|| dir.join(format!("{name}.txt")))
}

/// What the login screens and the game share: the detection globals and the file pair.
fn install_common(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set("SUPERWOW_VERSION", SUPERWOW_VERSION)?;
    g.set("SUPERWOW_STRING", SUPERWOW_STRING)?;

    // ImportFile(name) -> the text of Imports/<name>.txt, nil when there is none.
    g.set(
        "ImportFile",
        lua.create_function(|lua, name: Value| {
            let name = crate::script::binding_abi::string_arg(lua, name, "Usage: ImportFile(filename)")?;
            Ok(import_path(&name).and_then(|p| std::fs::read(p).ok()).map(|bytes| {
                lua.create_string(&bytes)
            }).transpose()?)
        })?,
    )?;
    // ExportFile(name, text): write Imports/<name>.txt, replacing it.
    g.set(
        "ExportFile",
        lua.create_function(|lua, (name, text): (Value, Value)| {
            let name = crate::script::binding_abi::string_arg(lua, name, "Usage: ExportFile(filename, text)")?;
            let text = crate::script::binding_abi::string_arg(lua, text, "Usage: ExportFile(filename, text)")?;
            if let Some(path) = import_path(&name) {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(path, text.as_bytes());
            }
            Ok(())
        })?,
    )?;
    Ok(())
}

/// The login, realm and character screens: SuperWoW's detection and its file pair, which the
/// realm's own AutoLogin account manager checks for.
pub(crate) fn install_glue(lua: &Lua) -> mlua::Result<()> {
    install_common(lua)
}

/// Publish the raid target board, star to skull, for the `mark1`-`mark8` tokens (core patch 0002).
/// `TrackUnit`'s guids; the app half hands them to the minimap.
pub static TRACKED: std::sync::RwLock<std::collections::BTreeSet<u64>> =
    std::sync::RwLock::new(std::collections::BTreeSet::new());

pub fn set_raid_marks(marks: [u64; 8]) {
    if let Ok(mut m) = crate::script::unit::RAID_MARKS.write() {
        *m = marks;
    }
}

/// Every spell the client data holds, set once by this mod's app half when the DBCs load.
/// The player's run and swim rates (f32 bits), published by the app each frame its speeds change.
pub static SELF_SPEEDS: [std::sync::atomic::AtomicU32; 2] =
    [std::sync::atomic::AtomicU32::new(0), std::sync::atomic::AtomicU32::new(0)];
/// The main and off hand's temporary enchantment ids (item field 25), 0 for none.
pub static WEAPON_TEMP_ENCHANT: [std::sync::atomic::AtomicU32; 2] =
    [std::sync::atomic::AtomicU32::new(0), std::sync::atomic::AtomicU32::new(0)];

static SPELLS: OnceLock<HashMap<u32, SpellRow>> = OnceLock::new();

/// Seat the spell table (`app/mod.rs`); a second call is ignored.
pub fn set_spells(rows: HashMap<u32, SpellRow>) {
    let _ = SPELLS.set(rows);
}

/// `SuperWoWhook.dll` carries `superwowInfo.lua`, which assigns these verbatim. The version is a
/// string, as the DLL's: addons read it through `tonumber` or for truthiness.
const SUPERWOW_VERSION: &str = "2.2";
const SUPERWOW_STRING: &str = "SuperWoW 2.2 by Balake";

/// A quest chat link in the DLL's own format, `|cffffff00|Hquest:%d:%d|h[%s]|h|r`.
fn quest_link(quest_id: u32, level: u32, title: &str) -> String {
    format!("|cffffff00|Hquest:{quest_id}:{level}|h[{title}]|h|r")
}

/// A guid as SuperWoW writes it: `0x` and 16 upper-case hex digits.
pub fn guid_string(guid: u64) -> String {
    format!("0x{guid:016X}")
}

/// A row or id argument under the DLL's `lua_isnumber` test: a number or numeric string is the
/// value, anything else raises the usage line. A negative or fractional number names no row.
fn id_arg(lua: &Lua, v: Value, usage: &'static str) -> mlua::Result<Option<u32>> {
    match crate::script::binding_abi::is_number(lua, v) {
        Some(n) => Ok((n >= 0.0 && n.is_finite() && n <= f64::from(u32::MAX)).then_some(n as u32)),
        None => Err(mlua::Error::RuntimeError(usage.into())),
    }
}

/// The 1-based quest log row `index` and its quest record, `None` on a header or past the end.
fn quest_at(model: &Model, index: u32) -> Option<(u32, &crate::script::quest_log::QuestRecordView)> {
    let row = (index as usize)
        .checked_sub(1)
        .and_then(|i| model.quest_log.entries.get(i))?;
    if row.is_header || row.quest_id == 0 {
        return None;
    }
    Some((row.quest_id, model.quest_store.records.get(&row.quest_id)?))
}

/// The CVars the DLL registers, with the defaults its registration passes (`0x10004b72`-
/// `0x10004cf8`), each at the value of a client that never touched it. All but `UncapSounds`
/// and `InterfaceVolume` are live (`app/mod.rs`): this client has no channel cap to lift and no
/// separate interface-sound bus, so those two are kept for addons and SuperAPI's panel only.
const CVARS: &[(&str, &str)] = &[
    ("FoV", "1.57079"),
    ("NameplateRange", "20"),
    ("NameplateMotion", "1"),
    ("ChatBubbleRange", "60"),
    ("ChatBubblesRaid", "1"),
    ("ChatBubblesBattleground", "1"),
    ("ChatBubblesWhisper", "1"),
    ("ChatBubblesCreatures", "1"),
    ("BackgroundSound", "0"),
    ("UncapSounds", "0"),
    ("InterfaceVolume", "1.0"),
    ("LootSparkle", "1"),
    ("HealingText", "1"),
    ("SelectionCircleStyle", "1"),
];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    crate::script::glue::octo_add_events(&["UNIT_CASTEVENT", "PLAYER_FOCUS_CHANGED"]);
    install_common(lua)?;
    let g = lua.globals();
    // The DLL registers its CVars natively, outside 1.12's 30 Lua-created ones; a saved value
    // wins over the default, as RegisterCVar does.
    {
        let register: mlua::Function = g.get("RegisterCVar")?;
        let get: mlua::Function = g.get("GetCVar")?;
        for (name, value) in CVARS {
            if get.call::<Option<String>>(*name).ok().flatten().is_some() {
                continue;
            }
            let before = lua.app_data_ref::<Model>().expect("model").cvar_lua_created;
            let r = register.call::<()>((*name, *value));
            lua.app_data_mut::<Model>().expect("model").cvar_lua_created = before;
            if let Err(e) = r {
                eprintln!("superwow: RegisterCVar {name}: {e}");
            }
        }
    }

    // GetQuestIDForLogIndex(index): the row's quest id, 0 on a header, nil past the end.
    g.set(
        "GetQuestIDForLogIndex",
        lua.create_function(|lua, index: Value| {
            let index = id_arg(lua, index, "Usage: GetQuestIDForLogIndex(questIndex)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(index
                .and_then(|i| (i as usize).checked_sub(1))
                .and_then(|i| model.quest_log.entries.get(i))
                .map(|row| row.quest_id))
        })?,
    )?;

    // GetQuestLinkForLogIndex(index): the row as a chat link; a header has none.
    g.set(
        "GetQuestLinkForLogIndex",
        lua.create_function(|lua, index: Value| {
            let index = id_arg(lua, index, "Usage: GetQuestLinkForLogIndex(questIndex)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(index
                .and_then(|i| quest_at(&model, i))
                .map(|(id, r)| quest_link(id, r.level, &r.title)))
        })?,
    )?;

    // GetQuestLinkForID(questID): the same for a quest named by id. Partial: answered from the
    // quest records the client holds (the log's), nil for any other quest. The DLL asks the
    // server for those, which is the same nil on its first call.
    g.set(
        "GetQuestLinkForID",
        lua.create_function(|lua, quest_id: Value| {
            let quest_id = id_arg(lua, quest_id, "Usage: GetQuestLinkForID(questID)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(quest_id
                .filter(|id| *id != 0)
                .and_then(|id| model.quest_store.records.get(&id).map(|r| (id, r)))
                .map(|(id, r)| quest_link(id, r.level, &r.title)))
        })?,
    )?;

    // UnitExists(unit) -> 1, guid: SuperWoW adds the unit's guid as a second return, the string
    // every guid-taking function accepts back ("0x" and 16 hex digits).
    let stock: mlua::Function = g.get("UnitExists")?;
    g.set(
        "UnitExists",
        lua.create_function(move |lua, token: Value| {
            let exists: Value = stock.call(token.clone())?;
            if matches!(exists, Value::Nil | Value::Boolean(false)) {
                return Ok(MultiValue::from_vec(vec![exists]));
            }
            let guid = match crate::script::binding_abi::optional_string(lua, &token) {
                Some(t) => {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    crate::script::unit::guid_of(lua, &model, &t)?
                }
                None => None,
            };
            let guid = match guid {
                Some(g) => Value::String(lua.create_string(guid_string(g))?),
                None => Value::Nil,
            };
            Ok(MultiValue::from_vec(vec![exists, guid]))
        })?,
    )?;

    // SetAutoloot([0|1]): SuperWoW's switch for 1.12's hard-coded shift-to-loot, over the
    // autoLootDefault CVar benilla's loot already reads. No argument asks: 1 or 0.
    lua.load(
        r#"-- UnitNameplate(unit): that unit's nameplate frame (ClassicAPI's lookup), nil with none.
        function UnitNameplate(unit)
            if type(unit) ~= "string" then error('Usage: UnitNameplate("unit")', 2) end
            if C_NamePlate and C_NamePlate.GetNamePlateForUnit then
                return C_NamePlate.GetNamePlateForUnit(unit)
            end
        end
        -- CursorPosition(): the world position of the mouseover unit, as UnitPosition answers it.
        function CursorPosition()
            return UnitPosition("mouseover")
        end
        function SetAutoloot(on)
            if on == nil then
                return (GetCVar("autoLootDefault") == "1") and 1 or 0
            end
            SetCVar("autoLootDefault", (on and on ~= 0 and on ~= "0") and "1" or "0")
        end
        -- CastSpellByName(spell[, unit]): SuperWoW's second argument may name a unit (or a guid)
        -- to cast on, not just 1.12's onSelf flag. Done the way pre-SuperWoW healing addons did:
        -- cast with no target in the way, put the spell on the unit, then restore the target.
        do
            local stock = CastSpellByName
            function CastSpellByName(spell, unit)
                if type(unit) ~= "string" or unit == "" then
                    return stock(spell, unit)
                end
                if not UnitExists(unit) then
                    return stock(spell)
                end
                if UnitIsUnit(unit, "player") then
                    return stock(spell, 1)
                end
                if UnitExists("target") and UnitIsUnit(unit, "target") then
                    return stock(spell)
                end
                local hadTarget = UnitExists("target")
                if hadTarget then ClearTarget() end
                stock(spell)
                if SpellIsTargeting() then
                    if SpellCanTargetUnit == nil or SpellCanTargetUnit(unit) then
                        SpellTargetUnit(unit)
                    else
                        SpellStopTargeting()
                    end
                end
                if hadTarget then TargetLastTarget() end
            end
        end

        -- Clickthrough([0|1]): click through lootless corpses. Stored and answered only for now:
        -- the world pick does not read it yet.
        local clickthrough = 0
        function Clickthrough(on)
            if on ~= nil then clickthrough = (on ~= 0 and on ~= "0") and 1 or 0 end
            return clickthrough
        end"#,
    )
    .set_name("@SuperWoW\\autoloot")
    .exec()?;

    // UnitPosition(unit) -> x, y, z: a unit's world position. Partial: answered for players
    // (yourself, party and raid members, players nearby), through the same read the world map
    // uses, and with z as 0. Nil for anything else, as SuperWoW answers a unit it cannot see.
    g.set(
        "UnitPosition",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::string_arg(lua, token, "Usage: UnitPosition(\"unit\")")?;
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &token)?
            };
            let pos = guid.and_then(|g| {
                crate::script::live::ask(lua, &crate::script::UnitMapPositionQuery(g)).flatten()
            });
            Ok(match pos {
                Some(p) => MultiValue::from_vec(vec![
                    Value::Number(f64::from(p.x)),
                    Value::Number(f64::from(p.y)),
                    Value::Number(0.0),
                ]),
                None => MultiValue::new(),
            })
        })?,
    )?;

    // CanLootUnit("unit"): 1 when that unit is a corpse whose UNIT_DYNFLAG_LOOTABLE is up for us
    // (the server raises it only for a looter), else nil. The usage line spells the name as the
    // DLL's own string does.
    g.set(
        "CanLootUnit",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::string_arg(lua, token, "Usage: CanlootUnit(\"unit\")")?;
            let loot = crate::script::unit::read_object(lua, &token, |u, _| u.dead && u.dynamic_flags & 0x1 != 0)
                .unwrap_or(false);
            Ok(crate::script::binding_abi::flag(loot))
        })?,
    )?;

    // GetSpeed() -> runSpeed, swimSpeed: the player's speed rates, yards a second (7 unbuffed).
    g.set(
        "GetSpeed",
        lua.create_function(|_, ()| {
            use std::sync::atomic::Ordering::Relaxed;
            let r = |i: usize| f64::from(f32::from_bits(SELF_SPEEDS[i].load(Relaxed)));
            Ok((r(0), r(1)))
        })?,
    )?;
    // GetWeaponEnchantID() -> mainHand, offHand: the temporary enchantment ids, nil for none.
    g.set(
        "GetWeaponEnchantID",
        lua.create_function(|_, ()| {
            use std::sync::atomic::Ordering::Relaxed;
            let id = |i: usize| match WEAPON_TEMP_ENCHANT[i].load(Relaxed) {
                0 => Value::Nil,
                e => Value::Integer(i64::from(e)),
            };
            Ok(MultiValue::from_vec(vec![id(0), id(1)]))
        })?,
    )?;

    // GetMapBoundaries(continentIndex, zoneIndex) -> the WorldMapArea loc rect (left, right, top,
    // bottom) of that map, zone 0 the continent; GetMapPositionWorldLoc(continent, zone, mapX,
    // mapY) -> the world x, y of a point on it (mapX runs along world Y, mapY along world X).
    fn loc_rect(lua: &Lua, c: Value, z: Value, usage: &'static str) -> mlua::Result<Option<(f32, f32, f32, f32)>> {
        let idx = |v: Value| -> mlua::Result<Option<i64>> {
            match v {
                Value::Nil => Ok(None),
                Value::Integer(i) => Ok(Some(i)),
                Value::Number(n) => Ok(Some(n as i64)),
                Value::String(s) => s.to_str().ok().and_then(|t| t.trim().parse::<f64>().ok()).map(|n| Some(n as i64)).ok_or_else(|| mlua::Error::runtime(usage)),
                _ => Err(mlua::Error::runtime(usage)),
            }
        };
        let (c, z) = (idx(c)?, idx(z)?.unwrap_or(0));
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        let Some(c) = c.filter(|c| *c >= 1) else { return Ok(None) };
        let Some(cont) = model.worldmap.continents.get(c as usize - 1) else { return Ok(None) };
        Ok(if z <= 0 { Some(cont.loc_rect) } else { cont.zones.get(z as usize - 1).map(|zv| zv.loc_rect) })
    }
    g.set(
        "GetMapBoundaries",
        lua.create_function(|lua, (c, z): (Value, Value)| {
            Ok(match loc_rect(lua, c, z, "Usage: GetMapBoundaries(continentIndex, zoneIndex)")? {
                Some((l, r, t, b)) => MultiValue::from_vec(
                    [l, r, t, b].iter().map(|v| Value::Number(f64::from(*v))).collect(),
                ),
                None => MultiValue::new(),
            })
        })?,
    )?;
    g.set(
        "GetMapPositionWorldLoc",
        lua.create_function(|lua, (c, z, mx, my): (Value, Value, Value, Value)| {
            const USAGE: &str = "Usage: GetMapPositionWorldLoc(continentIndex, zoneIndex, mapX, mapY)";
            let num = |v: &Value| match v {
                Value::Integer(i) => Some(*i as f64),
                Value::Number(n) => Some(*n),
                Value::String(s) => s.to_str().ok()?.trim().parse::<f64>().ok(),
                _ => None,
            };
            let (Some(u), Some(v)) = (num(&mx), num(&my)) else {
                return Err(mlua::Error::runtime(USAGE));
            };
            let Some((l, r, t, b)) = loc_rect(lua, c, z, USAGE)? else { return Ok(MultiValue::new()) };
            let wy = f64::from(l) - (f64::from(l) - f64::from(r)) * u;
            let wx = f64::from(t) - (f64::from(t) - f64::from(b)) * v;
            Ok(MultiValue::from_vec(vec![Value::Number(wx), Value::Number(wy)]))
        })?,
    )?;

    // SetMouseoverUnit([unit]): point the `mouseover` token at a unit (unit frames call it on
    // enter, so mouseover macros reach the frame's unit), or clear it with no argument. Answers 1
    // while `mouseover` then names a unit (core patch 0003).
    g.set(
        "SetMouseoverUnit",
        lua.create_function(|lua, token: Option<String>| {
            let guid = match token.as_deref() {
                Some(t) if !t.is_empty() => {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    crate::script::unit::guid_of(lua, &model, t).ok().flatten().unwrap_or(0)
                }
                _ => 0,
            };
            if let Ok(mut over) = crate::script::unit::MOUSEOVER_OVERRIDE.write() {
                *over = guid;
            }
            Ok((guid != 0).then_some(1))
        })?,
    )?;

    // FocusUnit([unit]) and ClearFocus(): the `focus` token (ClassicAPI's; the token itself is
    // this mod's core patch, beside the guid tokens). FocusUnit with no unit takes the target.
    g.set(
        "FocusUnit",
        lua.create_function(|lua, token: Option<String>| {
            let token = token.filter(|t| !t.is_empty()).unwrap_or_else(|| "target".into());
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &token).ok().flatten().unwrap_or(0)
            };
            set_focus(lua, guid);
            Ok(())
        })?,
    )?;
    g.set("ClearFocus", lua.create_function(|lua, ()| {
        set_focus(lua, 0);
        Ok(())
    })?)?;
    lua.load(
        r#"local f = CreateFrame("Frame")
        f:RegisterEvent("PLAYER_LOGIN")
        f:SetScript("OnEvent", function()
            if type(SlashCmdList) ~= "table" then return end
            SLASH_FOCUS1 = "/focus"
            SlashCmdList["FOCUS"] = function(msg) FocusUnit(msg) end
            SLASH_CLEARFOCUS1 = "/clearfocus"
            SlashCmdList["CLEARFOCUS"] = function() ClearFocus() end
        end)"#,
    )
    .set_name("@SuperWoW\\focus")
    .exec()?;

    // GetPlayerBuffID(buffIndex) -> the spell id of the player's aura at that position (the index
    // GetPlayerBuff answers), nil for an empty one.
    g.set(
        "GetPlayerBuffID",
        lua.create_function(|lua, index: Value| {
            let Some(pos) = crate::script::binding_abi::is_number(lua, index)
                .filter(|n| *n >= 0.0 && n.is_finite())
                .map(|n| n as usize)
            else {
                return Ok(None);
            };
            let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
            Ok(model.player_auras.get(pos).map(|a| a.spell_id).filter(|id| *id != 0))
        })?,
    )?;
    // CombatLogAdd(text [, addToRawLog]): a line in the combat log file. benilla's combat log
    // file is written from the combat log itself (classicapi), so the line is dropped.
    g.set("CombatLogAdd", lua.create_function(|_, _: mlua::MultiValue| Ok(()))?)?;

    // TrackUnit(unit) / UntrackUnit(unit): the unit shows on the minimap as a party member does.
    for (name, add) in [("TrackUnit", true), ("UntrackUnit", false)] {
        g.set(
            name,
            lua.create_function(move |lua, token: String| {
                let guid = {
                    let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
                    crate::script::unit::guid_of(lua, &model, &token).ok().flatten()
                };
                let Some(guid) = guid.filter(|g| *g != 0) else { return Ok(false) };
                if let Ok(mut t) = TRACKED.write() {
                    if add {
                        t.insert(guid);
                    } else {
                        t.remove(&guid);
                    }
                }
                Ok(true)
            })?,
        )?;
    }

    // SpellInfo(spellId) -> name, rank, texture, minRange, maxRange, for any spell in the
    // client's Spell.dbc, not only the player's book. Nothing for an unknown id. Without a range
    // row the pair is nil, not 0, which an addon would read as melee.
    g.set(
        "SpellInfo",
        lua.create_function(|lua, spell_id: Value| {
            let id = crate::script::binding_abi::is_number(lua, spell_id)
                .filter(|n| *n >= 0.0 && n.is_finite())
                .map(|n| n as u32);
            let Some(row) = id.and_then(|id| SPELLS.get()?.get(&id)) else {
                return Ok(MultiValue::new());
            };
            let s = |t: &str| lua.create_string(t).map(Value::String);
            Ok(MultiValue::from_vec(vec![
                s(&row.name)?,
                s(&row.rank)?,
                match &row.icon {
                    Some(icon) => s(icon)?,
                    None => Value::Nil,
                },
                row.range.map_or(Value::Nil, |(min, _)| Value::Number(f64::from(min))),
                row.range.map_or(Value::Nil, |(_, max)| Value::Number(f64::from(max))),
            ]))
        })?,
    )?;

    Ok(())
}

fn set_focus(lua: &Lua, guid: u64) {
    let changed = match crate::script::unit::FOCUS.write() {
        Ok(mut f) => std::mem::replace(&mut *f, guid) != guid,
        Err(_) => false,
    };
    if changed {
        crate::script::tick::fire_event_into(lua, "PLAYER_FOCUS_CHANGED", Vec::new());
    }
}
