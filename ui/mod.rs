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

    // nampower registers its own ImportFile/ExportFile after the client's tables, where SuperWoW
    // put its pair, so with both mods built in nampower's (installed first) are the ones kept.
    if !matches!(g.get::<Value>("ImportFile")?, Value::Nil) {
        return Ok(());
    }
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

/// `UnitPosition`'s read (`0x10007e40`): a held unit the player can assist (`CanAssist 0x6066f0`),
/// its world x, y, z (`0x5f1f10`).
pub struct UnitWorldPosition(pub u64);
impl crate::script::live::LiveQuery for UnitWorldPosition {
    type Answer = [f32; 3];
}
/// `CursorPosition`'s read (`0x10001220`): the world point `PickAtCursor` (`0x481190`) hits under
/// the cursor, x, y, z.
pub struct CursorWorldPoint;
impl crate::script::live::LiveQuery for CursorWorldPoint {
    type Answer = [f32; 3];
}
/// `GetMapPositionWorldLoc`'s ground (`0x69bff0`, flags `0x100`): the terrain's height under a
/// world x, y, traced from 100000 down to -100000.
pub struct GroundHeight(pub f32, pub f32);
/// `GetWeaponEnchantID`'s read (`0x10008910`): a held player's two visible weapon slots'
/// temporary enchantment ids (`0x5f0d60`, the slot block's `+0x10`); `None` for no such player.
pub struct WeaponTempEnchants(pub u64);
impl crate::script::live::LiveQuery for WeaponTempEnchants {
    type Answer = [u32; 2];
}
/// `UnitMana`/`UnitManaMax`'s extra for a druid (`0x10003130`, `0x10003200`): the guid the token
/// names is the player's, the player a druid, and its mana and maximum mana (`UNIT_FIELD_POWER1`,
/// `UNIT_FIELD_MAXPOWER1`) whatever its form's power.
pub struct DruidMana(pub u64);
impl crate::script::live::LiveQuery for DruidMana {
    type Answer = [u32; 2];
}
/// The token resolver's suffix reads (`0x100032d0`): a held unit's `UNIT_FIELD_CHARMEDBY`,
/// `UNIT_FIELD_CREATEDBY` and `UNIT_FIELD_SUMMON`; `None` while it is not held.
pub struct OwnerFields(pub u64);
impl crate::script::live::LiveQuery for OwnerFields {
    type Answer = [u64; 3];
}
pub const OWNER_FIELDS_CHARMED_BY: usize = 0;
pub const OWNER_FIELDS_CREATED_BY: usize = 1;
pub const OWNER_FIELDS_SUMMON: usize = 2;
/// `SetRaidTarget`'s local gate (`0x10003a10`): the player and the unit held, and the unit no
/// other player we cannot cooperate with (`CanCooperate 0x606ba0`).
pub struct LocalMarkable(pub u64);
impl crate::script::live::LiveQuery for LocalMarkable {
    type Answer = bool;
}
/// `UntrackUnit`'s test (`0x10007d30`): the object manager holds the guid (`0x468460`).
pub struct UnitHeld(pub u64);
impl crate::script::live::LiveQuery for UnitHeld {
    type Answer = bool;
}
/// `TrackUnit`'s gate (`0x10007c40`): the player and the unit held, and `CanAssist 0x6066f0`.
pub struct CanAssistUnit(pub u64);
impl crate::script::live::LiveQuery for CanAssistUnit {
    type Answer = bool;
}
impl crate::script::live::LiveQuery for GroundHeight {
    type Answer = f32;
}

/// `Clickthrough`'s and `SetAutoloot`'s switches (`0x100f1300`, `0x100f1301`), off at load and
/// never saved; the app half hands them to the pick filter and the loot byte.
pub static CLICKTHROUGH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static AUTOLOOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `CombatLogAdd`'s lines, raw-log flag first, which the app half writes to the log files.
pub static COMBAT_LOG_ADDS: std::sync::Mutex<Vec<(bool, String)>> = std::sync::Mutex::new(Vec::new());

/// `CastSpellByName`'s target guid and "click" switch for the cast its stock call submits, which
/// the host takes as it applies the cast.
pub static CAST_TARGET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static CAST_AT_CURSOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The world point under the cursor (WoW space), as the app half publishes it each frame.
pub static CURSOR_POINT: std::sync::Mutex<Option<[f32; 3]>> = std::sync::Mutex::new(None);

/// [`CURSOR_POINT`] now.
pub fn cursor_point() -> Option<[f32; 3]> {
    CURSOR_POINT.lock().ok().and_then(|p| *p)
}

/// The sound drivers, as FMOD's `FSOUND_GetNumDrivers`/`GetDriverName`/`GetDriver` answer them
/// for the DLL: the output devices' names and the index of the one in use, set by the app half.
pub static SOUND_DRIVERS: std::sync::Mutex<(Vec<String>, i32)> = std::sync::Mutex::new((Vec::new(), 0));

/// `SetRaidTarget(unit, index, 1)`'s local marks, guid and 1-based index (0 clears), which the app
/// half puts on the board without a packet.
pub static LOCAL_MARKS: std::sync::Mutex<Vec<(u64, i32)>> = std::sync::Mutex::new(Vec::new());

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

/// Format a guid as SuperWoW writes it (`0x` and 16 upper-case hex digits) on the stack.
#[inline]
fn guid_hex_bytes(guid: u64) -> [u8; 18] {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut buf = [0u8; 18];
    buf[0] = b'0';
    buf[1] = b'x';
    for i in 0..16 {
        buf[2 + i] = HEX[((guid >> (60 - i * 4)) & 0xF) as usize];
    }
    buf
}

/// A guid as SuperWoW writes it: `0x` and 16 upper-case hex digits.
pub fn guid_string(guid: u64) -> String {
    let buf = guid_hex_bytes(guid);
    String::from_utf8(buf.to_vec()).expect("ascii hex")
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
/// `0x10004cf8`), each at the value of a client that never touched it. All but `InterfaceVolume`
/// are live (`app/mod.rs`). `InterfaceVolume` does nothing audible in the DLL either: its callback
/// (`0x10001b70`) stores the clamped value where no code reads it and re-applies volumes to the
/// channels whose category bits (`[chan+0x38] & 0xa`) equal 0x20, which none can.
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
    crate::script::glue::octo_add_events(&["UNIT_CASTEVENT", "PLAYER_FOCUS_CHANGED", "RAW_COMBATLOG", "CREATE_CHATBUBBLE"]);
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

    // GetQuestIDForLogIndex(index) (`0x10008da0`): the row's quest id, nil on a header or past
    // the end.
    g.set(
        "GetQuestIDForLogIndex",
        lua.create_function(|lua, index: Value| {
            let index = id_arg(lua, index, "Usage: GetQuestIDForLogIndex(questIndex)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(index
                .and_then(|i| (i as usize).checked_sub(1))
                .and_then(|i| model.quest_log.entries.get(i))
                .filter(|row| !row.is_header)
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
    // every guid-taking function accepts back ("0x" and 16 hex digits). Answered directly off
    // `unit::presence_of` with a stack-formatted hex buffer (no nested `stock.call` or `UnitState`
    // build).
    g.set(
        "UnitExists",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::optional_string(lua, &token);
            crate::script::unit::check_unit_token(&token)?;
            let hit = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                token
                    .as_deref()
                    .and_then(|t| crate::script::unit::presence_of(lua, &model, t))
            };
            match hit {
                Some((guid, p)) if p.exists => {
                    let guid_val = if guid != 0 {
                        Value::String(lua.create_string(guid_hex_bytes(guid))?)
                    } else {
                        Value::Nil
                    };
                    Ok(MultiValue::from_vec(vec![Value::Integer(1), guid_val]))
                }
                _ => Ok(MultiValue::from_vec(vec![Value::Nil])),
            }
        })?,
    )?;

    lua.load(
        r#"-- UnitNameplate(unit): that unit's nameplate frame (ClassicAPI's lookup), nil with none.
        function UnitNameplate(unit)
            if type(unit) ~= "string" then error('Usage: UnitNameplate("unit")', 2) end
            if C_NamePlate and C_NamePlate.GetNamePlateForUnit then
                return C_NamePlate.GetNamePlateForUnit(unit)
            end
        end
"#,
    )
    .set_name("@SuperWoW\\nameplate")
    .exec()?;

    // UnitMana("unit") / UnitManaMax("unit") (`0x10003130`, `0x10003200`): the stock answer,
    // then for the player when a druid a second return, its mana (or maximum mana) in any form.
    for (name, max) in [("UnitMana", false), ("UnitManaMax", true)] {
        let stock: mlua::Function = g.get(name)?;
        g.set(
            name,
            lua.create_function(move |lua, args: MultiValue| {
                let token = args.front().and_then(|v| crate::script::binding_abi::optional_string(lua, v));
                let mut out: MultiValue = stock.call(args)?;
                let guid = token.and_then(|t| {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    crate::script::unit::guid_of(lua, &model, &t).ok().flatten()
                });
                if let Some(mana) = guid.filter(|g| *g != 0).and_then(|g| crate::script::live::ask(lua, &DruidMana(g))) {
                    out.push_back(Value::Integer(i64::from(mana[usize::from(max)])));
                }
                Ok(out)
            })?,
        )?;
    }

    // GetSpellName(id, bookType) (`0x10003be0`): name, rank and the spell id, or three nils.
    g.set(
        "GetSpellName",
        lua.create_function(|lua, (id, book_type): (Value, Value)| {
            let (id, book_type) = crate::script::spellbook::spell_slot_args(lua, id, book_type, "GetSpellName")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let slot = crate::script::spellbook::book_slot(lua, &model, id, &book_type).filter(|s| s.spell_id != 0);
            Ok(match slot {
                Some(slot) => MultiValue::from_vec(vec![
                    Value::String(lua.create_string(&slot.name)?),
                    Value::String(lua.create_string(slot.rank.as_deref().unwrap_or(""))?),
                    Value::Integer(i64::from(slot.spell_id)),
                ]),
                None => MultiValue::from_vec(vec![Value::Nil, Value::Nil, Value::Nil]),
            })
        })?,
    )?;

    // GetActionText(slot) (`0x100040b0`): three values, the macro's name (nil for any other
    // kind), the kind ("MACRO", "SPELL" or "ITEM") and the id (the macro's 1-based index, the
    // spell's or the item's id); an empty slot is three nils.
    g.set(
        "GetActionText",
        lua.create_function(|lua, slot: Value| {
            let slot = crate::script::binding_abi::number_arg(lua, slot, "Usage: GetActionText(slot)")?;
            // ClassicAPI's equipment set button answers its name alone.
            if let Some(set) = u32::try_from(slot).ok().and_then(|s| crate::script::action::octo_slot_set(lua, s)) {
                let name = crate::script::action::octo_set_info(lua, set).map(|(name, _)| name);
                return Ok(MultiValue::from_vec(vec![name.map_or(Ok(Value::Nil), |n| {
                    lua.create_string(&n).map(Value::String)
                })?]));
            }
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let Some(s) = u32::try_from(slot).ok().and_then(|s| model.actions.get(&s)) else {
                return Ok(MultiValue::from_vec(vec![Value::Nil, Value::Nil, Value::Nil]));
            };
            let kind = |k: &str| lua.create_string(k).map(Value::String);
            Ok(MultiValue::from_vec(match crate::script::action::macro_slot_id(s.kind, s.action) {
                Some(id) => vec![
                    match model.macros.by_id(id) {
                        Some(m) => Value::String(lua.create_string(&m.name)?),
                        None => Value::Nil,
                    },
                    kind("MACRO")?,
                    model.macros.index_of_id(id).filter(|_| id != 0).map_or(Value::Nil, |i| Value::Integer(i as i64)),
                ],
                None if s.kind & 0x80 != 0 => vec![Value::Nil, kind("ITEM")?, Value::Integer(i64::from(s.action))],
                None => vec![Value::Nil, kind("SPELL")?, Value::Integer(i64::from(s.action))],
            }))
        })?,
    )?;

    // LootSlot(slot [, force]) (`0x10003e90`): the second argument through the flag coercion
    // (`0x6f1c10`, default 0), then `neg; sbb; lea edx,[eax+1]` (`0x10003eee`-`0x10003efa`): with
    // no force, 1.12's own confirm of a pending bind (`0x4c2790(slot, 1)`); with force, the take
    // a row's click makes (`0x4c2790(slot, 0)`).
    g.set(
        "LootSlot",
        lua.create_function(|lua, args: MultiValue| {
            let mut it = args.into_iter();
            let slot = crate::script::binding_abi::index_arg32(
                lua,
                it.next().unwrap_or(Value::Nil),
                "Usage: LootSlot(slot [, force])",
            )?;
            let force = crate::script::binding_abi::flag_or_default(it.next().as_ref(), 0) != 0;
            let call = if force {
                crate::script::loot::LootCall::Take(slot)
            } else {
                crate::script::loot::LootCall::Confirm(slot)
            };
            crate::script::calls::submit(lua, crate::script::ScriptCall::Loot(call))
        })?,
    )?;

    // GetWeaponEnchantInfo(["unit"]) (`0x10003f90`): with a unit, the names of a player's two
    // temporary weapon enchantments (SpellItemEnchantment), nil for none; nil for a unit that is
    // not a player. With none, 1.12's own six values.
    {
        let stock: mlua::Function = g.get("GetWeaponEnchantInfo")?;
        g.set(
            "GetWeaponEnchantInfo",
            lua.create_function(move |lua, args: MultiValue| {
                let token = match args.front() {
                    Some(v @ (Value::String(_) | Value::Integer(_) | Value::Number(_))) => {
                        crate::script::binding_abi::optional_string(lua, v)
                    }
                    _ => None,
                };
                let Some(token) = token else { return stock.call::<MultiValue>(args) };
                let guid = {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    crate::script::unit::guid_of(lua, &model, &token).ok().flatten()
                };
                let ids = guid.filter(|g| *g != 0).and_then(|g| crate::script::live::ask(lua, &WeaponTempEnchants(g)));
                let Some(ids) = ids else { return Ok(MultiValue::from_vec(vec![Value::Nil])) };
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let mut out = Vec::with_capacity(2);
                for id in ids {
                    out.push(match model.enchant_names.get(&id).filter(|_| id != 0) {
                        Some(n) => Value::String(lua.create_string(n)?),
                        None => Value::Nil,
                    });
                }
                Ok(MultiValue::from_vec(out))
            })?,
        )?;
    }

    // GetTradeSkillItemLink(index [, spellLink]) (`0x10003820`): with the flag, the recipe's own
    // spell as an enchant link, `|cffffffff|Henchant:%d|h[%s]|h|r`; without, 1.12's item link.
    {
        let stock: mlua::Function = g.get("GetTradeSkillItemLink")?;
        g.set(
            "GetTradeSkillItemLink",
            lua.create_function(move |lua, args: MultiValue| {
                if crate::script::binding_abi::flag_or_default(args.get(1), 0) == 0 {
                    return stock.call::<MultiValue>(args);
                }
                let index = crate::script::binding_abi::number_arg(
                    lua,
                    args.front().cloned().unwrap_or(Value::Nil),
                    "Usage: GetTradeSkillItemLink(index[, spellLink])",
                )?;
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let link = usize::try_from(index)
                    .ok()
                    .and_then(|i| crate::script::tradeskill::recipe_at(&model, i))
                    .filter(|r| r.spell_id != 0)
                    .map(|r| format!("|cffffffff|Henchant:{}|h[{}]|h|r", r.spell_id, r.name));
                Ok(match link {
                    Some(l) => MultiValue::from_vec(vec![Value::String(lua.create_string(&l)?)]),
                    None => MultiValue::new(),
                })
            })?,
        )?;
    }

    // CastSpellByName(name [, "unit"]) (`0x10002e90`): a string second argument names the target
    // the cast takes in the selection's place, untouched: "1" the player, "0" the selection,
    // "click" the selection with a ground spell then bound at the point under the cursor, any
    // other a unit token or guid. Anything else is 1.12's onSelf flag.
    {
        let stock: mlua::Function = g.get("CastSpellByName")?;
        g.set(
            "CastSpellByName",
            lua.create_function(move |lua, args: MultiValue| {
                use std::sync::atomic::Ordering::Relaxed;
                const USAGE: &str = "Usage: CastSpellByName(name [, \"unit\"])";
                let mut it = args.into_iter();
                let name = match it.next() {
                    Some(v @ (Value::String(_) | Value::Integer(_) | Value::Number(_))) => v,
                    _ => return Err(mlua::Error::runtime(USAGE)),
                };
                let unit = it.next();
                let token = match &unit {
                    Some(v @ (Value::String(_) | Value::Integer(_) | Value::Number(_))) => {
                        crate::script::binding_abi::optional_string(lua, v)
                    }
                    _ => None,
                };
                let Some(token) = token else {
                    return stock.call::<()>((name, unit));
                };
                match token.as_str() {
                    "1" => return stock.call::<()>((name, 1)),
                    "0" => return stock.call::<()>(name),
                    t if t.eq_ignore_ascii_case("click") => {
                        CAST_AT_CURSOR.store(true, Relaxed);
                        let r = stock.call::<()>(name);
                        CAST_AT_CURSOR.store(false, Relaxed);
                        return r;
                    }
                    _ => {}
                }
                let guid = {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    crate::script::unit::guid_of(lua, &model, &token).ok().flatten().unwrap_or(0)
                };
                CAST_TARGET.store(guid, Relaxed);
                let r = stock.call::<()>(name);
                CAST_TARGET.store(0, Relaxed);
                r
            })?,
        )?;
    }

    // GetSoundDevices() -> numDrivers, currentDriver, name1, ... (`0x10008c10`);
    // GetNumSoundDrivers() (`0x10008ca0`); GetLoadedSoundDriver() (`0x10008cd0`), 0-based;
    // GetSoundDriverName(driverIndex) (`0x10008d00`), 0-based, nil past the end or for no name.
    let drivers = || SOUND_DRIVERS.lock().map(|d| d.clone()).unwrap_or_default();
    g.set(
        "GetSoundDevices",
        lua.create_function(move |lua, ()| {
            let (names, current) = drivers();
            let mut out = vec![Value::Integer(names.len() as i64), Value::Integer(i64::from(current))];
            for n in &names {
                out.push(Value::String(lua.create_string(n)?));
            }
            Ok(MultiValue::from_vec(out))
        })?,
    )?;
    g.set("GetNumSoundDrivers", lua.create_function(move |_, ()| Ok(drivers().0.len() as i64))?)?;
    g.set("GetLoadedSoundDriver", lua.create_function(move |_, ()| Ok(drivers().1))?)?;
    g.set(
        "GetSoundDriverName",
        lua.create_function(move |lua, index: Value| {
            let n = crate::script::binding_abi::is_number(lua, index)
                .ok_or_else(|| mlua::Error::runtime("Usage: GetSoundDriverName(driverIndex)"))?;
            let (names, _) = drivers();
            Ok((n >= 0.0).then(|| names.get(n as usize).filter(|s| !s.is_empty()).cloned()).flatten())
        })?,
    )?;

    // SetRaidTarget(unit, index [, local]) (`0x10003a10`): with the flag, the mark is this
    // client's alone: the unit's old icon cleared and the new one set on the board, no packet,
    // RAID_TARGET_UPDATE signalled; a player we cannot cooperate with refuses with 0x1c5.
    {
        let stock: mlua::Function = g.get("SetRaidTarget")?;
        g.set(
            "SetRaidTarget",
            lua.create_function(move |lua, args: MultiValue| {
                if crate::script::binding_abi::flag_or_default(args.get(2), 0) == 0 {
                    return stock.call::<()>(args);
                }
                const USAGE: &str = "Usage: SetRaidTarget(unit, index)";
                let unit = crate::script::binding_abi::string_arg(lua, args.front().cloned().unwrap_or(Value::Nil), USAGE)?;
                let index = crate::script::binding_abi::is_number(lua, args.get(1).cloned().unwrap_or(Value::Nil))
                    .ok_or_else(|| mlua::Error::runtime(USAGE))?;
                let guid = {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    crate::script::unit::guid_of(lua, &model, &unit)?.unwrap_or(0)
                };
                if guid == 0 || crate::script::live::ask(lua, &LocalMarkable(guid)) != Some(true) {
                    if let Some(r) = crate::messages::by_id(0x1c5) {
                        crate::script::calls::display_error(lua, r.key)?;
                    }
                    return Ok(());
                }
                if let Ok(mut q) = LOCAL_MARKS.lock() {
                    q.push((guid, index as i32));
                }
                Ok(())
            })?,
        )?;
    }

    // frame:GetName([guid]) (`0x100036a0`): with a true flag, the guid of the unit a nameplate
    // frame stands for (the frame's `+0x4e8`), "0x" and 16 hex digits; without, 1.12's name.
    g.set(
        "__superwow_plate_guid",
        lua.create_function(|lua, frame: mlua::Table| {
            let h = crate::script::object::frame_handle_of(lua, &frame)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let guid = model.nameplates.octo_live().into_iter().find(|(f, _)| *f == h).map_or(0, |(_, g)| g);
            Ok(guid_string(guid))
        })?,
    )?;
    lua.load(
        r#"local guid = __superwow_plate_guid
        local KINDS = { "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame", "Slider",
            "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model", "PlayerModel",
            "DressUpModel", "TabardModel", "ColorSelect", "SimpleHTML", "GameTooltip", "Minimap" }
        local done = {}
        for _, kind in ipairs(KINDS) do
            local ok, frame = pcall(CreateFrame, kind)
            local mt = ok and frame and getmetatable(frame)
            local methods = mt and mt.__index
            if type(methods) == "table" and type(methods.GetName) == "function" and not done[methods] then
                done[methods] = true
                local stock = methods.GetName
                methods.GetName = function(self, flag)
                    if flag and flag ~= 0 and flag ~= "0" then return guid(self) end
                    return stock(self)
                end
            end
            if ok and frame and frame.Hide then frame:Hide() end
        end"#,
    )
    .set_name("@SuperWoW\\getname")
    .exec()?;

    // Clickthrough([on]) (`0x10008020`) and SetAutoloot([on]) (`0x10008070`): with an argument
    // (`GetScriptFlagArg 0x6f1c10`, so nil is off), set the switch; either way answer it, 0 or 1.
    // Clickthrough lets a click pass through a dead creature with nothing to loot or skin;
    // SetAutoloot takes every loot whole, as Shift does.
    for (name, switch) in [("Clickthrough", &CLICKTHROUGH), ("SetAutoloot", &AUTOLOOT)] {
        g.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                use std::sync::atomic::Ordering::Relaxed;
                let v = crate::script::binding_abi::flag_or_default(args.iter().next(), -1);
                if v != -1 {
                    switch.store(v != 0, Relaxed);
                }
                Ok(i32::from(switch.load(Relaxed)))
            })?,
        )?;
    }

    // UnitPosition(unit) -> x, y, z (`0x10007e40`): the world position of a held unit the player
    // can assist; nil otherwise.
    g.set(
        "UnitPosition",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::string_arg(lua, token, "Usage: UnitPosition(\"unit\")")?;
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &token)?
            };
            let pos = guid.filter(|g| *g != 0).and_then(|g| crate::script::live::ask(lua, &UnitWorldPosition(g)));
            Ok(match pos {
                Some(p) => MultiValue::from_vec(p.iter().map(|v| Value::Number(f64::from(*v))).collect()),
                None => MultiValue::from_vec(vec![Value::Nil]),
            })
        })?,
    )?;
    // CursorPosition() -> x, y, z (`0x100082b0`): the world point under the cursor; nil with none.
    g.set(
        "CursorPosition",
        lua.create_function(|lua, ()| {
            Ok(match crate::script::live::ask(lua, &CursorWorldPoint) {
                Some(p) => MultiValue::from_vec(p.iter().map(|v| Value::Number(f64::from(*v))).collect()),
                None => MultiValue::from_vec(vec![Value::Nil]),
            })
        })?,
    )?;

    // CanLootUnit("unit") (`0x10008200`): 1 when the unit's UNIT_DYNFLAG_LOOTABLE is up for us
    // (the server raises it only for a looter), else nil; the DLL tests the flag alone. The usage
    // line spells the name as the DLL's own string does.
    g.set(
        "CanLootUnit",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::string_arg(lua, token, "Usage: CanlootUnit(\"unit\")")?;
            let loot = crate::script::unit::read_object(lua, &token, |u, _| u.dynamic_flags & 0x1 != 0)
                .unwrap_or(false);
            Ok(crate::script::binding_abi::flag(loot))
        })?,
    )?;

    // GetSpeed() -> runSpeed, swimSpeed: the player's speed rates, yards a second (7 unbuffed).
    g.set(
        "GetSpeed",
        lua.create_function(|_, ()| {
            use std::sync::atomic::Ordering::Relaxed;
            // `0x10008880`: nil with no player movement block yet.
            let r = |i: usize| f64::from(f32::from_bits(SELF_SPEEDS[i].load(Relaxed)));
            Ok(if r(0) == 0.0 && r(1) == 0.0 {
                MultiValue::from_vec(vec![Value::Nil])
            } else {
                MultiValue::from_vec(vec![Value::Number(r(0)), Value::Number(r(1))])
            })
        })?,
    )?;
    // GetWeaponEnchantID(["unit"]) -> mainHand, offHand (`0x10008910`): a player's temporary
    // weapon enchantment ids off its visible items, nil for none; the player with no unit. A
    // unit that is not a player, or not held, is one nil.
    g.set(
        "GetWeaponEnchantID",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::optional_string(lua, &token).unwrap_or_else(|| "player".into());
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::unit::guid_of(lua, &model, &token).ok().flatten()
            };
            let ids = guid.filter(|g| *g != 0).and_then(|g| crate::script::live::ask(lua, &WeaponTempEnchants(g)));
            Ok(match ids {
                Some(ids) => MultiValue::from_vec(
                    ids.iter().map(|e| if *e == 0 { Value::Nil } else { Value::Integer(i64::from(*e)) }).collect(),
                ),
                None => MultiValue::from_vec(vec![Value::Nil]),
            })
        })?,
    )?;

    // GetMapBoundaries(continentIndex, zoneIndex) -> left, right, top, bottom (`0x100085b0`): the
    // WorldMapArea rect of that map, zone 0 the continent. GetMapPositionWorldLoc(continentIndex,
    // zoneIndex, mapX, mapY) -> x, y, z (`0x10008350`): the world point under a map point, z the
    // terrain's height there (0 where none is loaded). Every argument must be a number (the
    // usage line otherwise); an index naming no map is one nil.
    fn loc_rect(lua: &Lua, c: f64, z: f64) -> Option<(f32, f32, f32, f32)> {
        let (c, z) = ((c - 1.0) as i64, (z - 1.0) as i64);
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        let cont = model.worldmap.continents.get(usize::try_from(c).ok()?)?;
        match z {
            -1 => Some(cont.loc_rect),
            z => cont.zones.get(usize::try_from(z).ok()?).map(|zv| zv.loc_rect),
        }
    }
    fn nums<const N: usize>(lua: &Lua, args: MultiValue, usage: &'static str) -> mlua::Result<[f64; N]> {
        let mut out = [0.0; N];
        let mut it = args.into_iter();
        for slot in &mut out {
            let v = it.next().unwrap_or(Value::Nil);
            *slot = crate::script::binding_abi::is_number(lua, v).ok_or_else(|| mlua::Error::runtime(usage))?;
        }
        Ok(out)
    }
    g.set(
        "GetMapBoundaries",
        lua.create_function(|lua, args: MultiValue| {
            let [c, z] = nums::<2>(lua, args, "Usage: GetMapBoundaries(continentIndex, zoneIndex)")?;
            Ok(match loc_rect(lua, c, z) {
                Some((l, r, t, b)) => MultiValue::from_vec(
                    [l, r, t, b].iter().map(|v| Value::Number(f64::from(*v))).collect(),
                ),
                None => MultiValue::from_vec(vec![Value::Nil]),
            })
        })?,
    )?;
    g.set(
        "GetMapPositionWorldLoc",
        lua.create_function(|lua, args: MultiValue| {
            let [c, z, u, v] = nums::<4>(lua, args, "Usage: GetMapPositionWorldLoc(continentIndex, zoneIndex, mapX, mapY)")?;
            let Some((l, r, t, b)) = loc_rect(lua, c, z) else { return Ok(MultiValue::from_vec(vec![Value::Nil])) };
            let (u, v) = (u as f32, v as f32);
            let wx = (b - t) * v + t;
            let wy = (r - l) * u + l;
            let wz = crate::script::live::ask(lua, &GroundHeight(wx, wy)).unwrap_or(0.0);
            Ok(MultiValue::from_vec([wx, wy, wz].iter().map(|n| Value::Number(f64::from(*n))).collect()))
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
            let n = crate::script::binding_abi::is_number(lua, index)
                .ok_or_else(|| mlua::Error::runtime("Usage: GetPlayerBuffID(buffIndex)"))?;
            let Some(pos) = Some(n).filter(|n| *n >= 0.0 && n.is_finite()).map(|n| n as usize) else {
                return Ok(None);
            };
            let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
            Ok(model.player_auras.get(pos).map(|a| a.spell_id).filter(|id| *id != 0))
        })?,
    )?;
    // CombatLogAdd("text" [, addToRawLog]) (`0x10007b60`): a stamped line in WoWCombatLog.txt,
    // or with the flag in WoWRawCombatLog.txt, whether or not combat logging is on (both in
    // benilla-config/Logs). Answers 1.
    g.set(
        "CombatLogAdd",
        lua.create_function(|lua, args: MultiValue| {
            const USAGE: &str = "Usage: CombatLogAdd(\"text\" [, addToRawLog])";
            let mut it = args.into_iter();
            let text = match it.next() {
                Some(v @ (Value::String(_) | Value::Integer(_) | Value::Number(_))) => {
                    crate::script::binding_abi::string_arg(lua, v, USAGE)?
                }
                _ => return Err(mlua::Error::runtime(USAGE)),
            };
            let raw = crate::script::binding_abi::flag_or_default(it.next().as_ref(), 0) != 0;
            if let Ok(mut q) = COMBAT_LOG_ADDS.lock() {
                q.push((raw, text));
            }
            Ok(1)
        })?,
    )?;

    // TrackUnit("unit") (`0x10007c40`): a unit the player can assist shows on the minimap as a
    // party member does; 1, or nil with ERR 0x129 when it cannot be tracked. UntrackUnit("unit")
    // (`0x10007d30`) takes it off and answers nothing (nil with the error for a unit not held);
    // UntrackUnit("all") clears every one and answers 1.
    fn unit_guid(lua: &Lua, token: &str) -> Option<u64> {
        let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
        crate::script::unit::guid_of(lua, &model, token).ok().flatten().filter(|g| *g != 0)
    }
    fn untrackable(lua: &Lua) -> mlua::Result<()> {
        match crate::messages::by_id(0x129) {
            Some(r) => crate::script::calls::display_error(lua, r.key),
            None => Ok(()),
        }
    }
    g.set(
        "TrackUnit",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::string_arg(lua, token, "Usage: TrackUnit(\"unit\")")?;
            let guid = unit_guid(lua, &token)
                .filter(|g| crate::script::live::ask(lua, &CanAssistUnit(*g)) == Some(true));
            let Some(guid) = guid else {
                untrackable(lua)?;
                return Ok(None);
            };
            if let Ok(mut t) = TRACKED.write() {
                t.insert(guid);
            }
            Ok(Some(1))
        })?,
    )?;
    g.set(
        "UntrackUnit",
        lua.create_function(|lua, token: Value| {
            let token = crate::script::binding_abi::string_arg(lua, token, "Usage: UntrackUnit(\"unit\")")?;
            if token.len() >= 3 && token[..3].eq_ignore_ascii_case("all") {
                if let Ok(mut t) = TRACKED.write() {
                    t.clear();
                }
                return Ok(MultiValue::from_vec(vec![Value::Integer(1)]));
            }
            let held = unit_guid(lua, &token).filter(|g| crate::script::live::ask(lua, &UnitHeld(*g)) == Some(true));
            match held {
                Some(guid) => {
                    if let Ok(mut t) = TRACKED.write() {
                        t.remove(&guid);
                    }
                }
                None => untrackable(lua)?,
            }
            Ok(MultiValue::new())
        })?,
    )?;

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
