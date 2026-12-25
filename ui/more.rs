//! The native half of `ui/lua/more.lua`: ClassicAPI v1.26.1's small functions that read the
//! client's own tables or the player at the call (`src/time/Server.cpp`, `src/cvar/Info.cpp`,
//! `src/console/Shell.cpp`, `src/encoding/Hex.cpp`, `src/spell/AutoAttack.cpp`, `CastCount.cpp`,
//! `IsCurrent.cpp`, `IsSelfBuff.cpp`, `RecordFields.cpp`, `src/unit/Pet.cpp`).

use mlua::benilla_lua::heap::NativeFn;
use mlua::benilla_lua::value::V;
use mlua::{Lua, MultiValue, Table, Value};

use super::spell::{as_id, book_slot_id, resolve_spell_id, row};
use crate::script::binding_abi::is_number;
use crate::script::live::{ask, LiveQuery};
use crate::script::Model;

/// `Time::Server`'s two clocks: the realm's wall clock as the epoch that reads back to its digits
/// under UTC (`RealmClockEpoch`), and the server's own epoch, `None` before its sync.
pub struct ClocksNow;

impl LiveQuery for ClocksNow {
    type Answer = (Option<i64>, Option<i64>);
}

/// The spell the player channels, 0 for none.
pub struct ChannelNow;

impl LiveQuery for ChannelNow {
    type Answer = u32;
}

/// A held unit's facts, by guid; the answer is `None` for a unit the client does not hold.
pub struct UnitFactsNow(pub u64);

#[derive(Clone, Copy, Debug, Default)]
pub struct UnitFacts {
    /// `Unit::Identity::OwnerGuid`: CHARMEDBY, else CREATEDBY.
    pub owner: u64,
    /// `0x605570`'s `CreatureType.dbc` id.
    pub creature_type: u32,
    /// The cached template's `CreatureFamily.dbc` id, 0 for none.
    pub family: u32,
    /// `UNIT_FIELD_FLAGS`.
    pub flags: u32,
    /// Radians from north, counter-clockwise.
    pub facing: f32,
    /// `UNIT_FIELD_BYTES_0`'s power slot, and `UNIT_FIELD_MAXPOWER1..5`.
    pub power_slot: u8,
    pub max_power: [u32; 5],
    /// `UNIT_DYNFLAG_LOOTABLE`.
    pub lootable: bool,
}

impl LiveQuery for UnitFactsNow {
    type Answer = Option<UnitFacts>;
}

/// `Object::ClosestByEntry::Find`: the nearest held creature (or game object) of a template,
/// `(x, y, distance)`.
pub struct ClosestNow {
    pub entry: u32,
    pub object: bool,
}

impl LiveQuery for ClosestNow {
    type Answer = Option<(f32, f32, f64)>;
}

/// A `CreatureFamily.dbc` row's name and icon, by id, and the ids that have one.
pub struct FamiliesNow;

impl LiveQuery for FamiliesNow {
    type Answer = Vec<(u32, String, String)>;
}

/// `CreatureType.dbc`'s names by id.
pub struct TypesNow;

impl LiveQuery for TypesNow {
    type Answer = Vec<(u32, String)>;
}

/// The held units a loot request reaches (`src/loot/Request.cpp` `IsLootable`, `InReach`).
pub struct NearbyLootNow;

impl LiveQuery for NearbyLootNow {
    type Answer = Vec<u64>;
}

/// A `Talent.dbc` row by class, tab and index, 1-based: its id and rank spells.
pub struct TalentRowNow {
    pub class: u32,
    pub tab: usize,
    pub index: usize,
}

impl LiveQuery for TalentRowNow {
    type Answer = Option<(u32, Vec<u32>)>;
}

/// Whether a spell is a talent's rank or trained from one, or shares a talent's name
/// (`Talent::SpellSet::IsTalentLine`).
pub struct TalentLineNow(pub u32);

impl LiveQuery for TalentLineNow {
    type Answer = bool;
}

/// `Languages.dbc`'s name by id.
pub struct LanguageNow(pub u32);

impl LiveQuery for LanguageNow {
    type Answer = Option<String>;
}

/// The guid each raid mark is on, star to skull.
pub struct MarksNow;

impl LiveQuery for MarksNow {
    type Answer = [u64; 8];
}

/// The active player's own: `PLAYER_SELF_RES_SPELL`, `PLAYER_FLAGS`, a logout under way.
pub struct SelfNow;

impl LiveQuery for SelfNow {
    type Answer = (u32, u32, bool);
}

/// A skill line's name, and the player's `(rank, max, bonus)` in it.
pub struct SkillLineNow(pub u32);

impl LiveQuery for SkillLineNow {
    type Answer = (Option<String>, Option<(u32, u32, u32)>);
}

/// The skill line a spell is filed under for the player (`FindSkillIDForSpell`), 0 for none.
pub struct SpellLineNow(pub u32);

impl LiveQuery for SpellLineNow {
    type Answer = u32;
}

/// A held item object's `(ITEM_FIELD_FLAGS, temporary enchant id, ms left if timed, charges)`.
pub struct ItemObjectNow(pub u64);

impl LiveQuery for ItemObjectNow {
    type Answer = (u32, u32, Option<u64>, u32);
}

/// One quest row of the open conversation: id, title, level, wire status.
#[derive(Clone)]
pub struct TalkQuest {
    pub id: u32,
    /// The quest's `QuestInfo.dbc` id off its cached record, 0 while unknown.
    pub info: u32,
    pub title: String,
    pub level: u32,
    pub active: bool,
    pub complete: bool,
}

/// The conversation open now (`gossip/Info.cpp`): a gossip menu's, else a quest greeting's.
#[derive(Clone, Default)]
pub struct Talk {
    /// 0 none, 1 gossip, 2 greeting.
    pub kind: u8,
    pub text: String,
    pub quests: Vec<TalkQuest>,
    /// `(wire index, icon, label)`.
    pub options: Vec<(u32, u8, String)>,
}

pub struct TalkNow;

impl LiveQuery for TalkNow {
    type Answer = Talk;
}

/// The creature template cache's record: name, subname, type, family, rank, display.
pub struct CreatureRecordNow(pub u32);

impl LiveQuery for CreatureRecordNow {
    type Answer = Option<(String, String, [u32; 4])>;
}

/// `UNIT_FLAG_PLAYER_CONTROLLED` and `UNIT_FLAG_NOT_SELECTABLE`.
const PLAYER_CONTROLLED: u32 = 0x8;
const NOT_SELECTABLE: u32 = 0x0200_0000;

fn is_player(guid: u64) -> bool {
    guid != 0 && guid >> 48 == 0
}

/// The guid and facts of the unit a string argument names; `None` for nobody and for a unit out
/// of view. An unknown token raises, as the resolver does.
fn unit_facts(lua: &Lua, v: &Value) -> mlua::Result<Option<(u64, UnitFacts)>> {
    let Some(token) = c_string(lua, v) else { return Ok(None) };
    let token = String::from_utf8_lossy(&token).into_owned();
    let guid = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        crate::script::unit::guid_of(lua, &model, &token)?
    };
    let Some(guid) = guid.filter(|&g| g != 0) else { return Ok(None) };
    Ok(ask(lua, &UnitFactsNow(guid)).flatten().map(|f| (guid, f)))
}

fn player_guid(lua: &Lua) -> u64 {
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    crate::script::unit::unit_guid_of(lua, &model, "player")
}

/// The unit functions: `src/unit/Pet.cpp`, `Facing.cpp`, `CreatureFamily.cpp`, `Targetable.cpp`,
/// `ClosestPosition.cpp`, and `src/creature/Info.cpp`'s template and family readers.
fn install_units(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    type Test = fn(u64, &UnitFacts, u64) -> bool;
    let tests: [(&str, Test); 3] = [
        ("UnitIsMinion", |guid, f, _| {
            is_player(f.owner) || (f.flags & PLAYER_CONTROLLED != 0 && !is_player(guid))
        }),
        // A beast is a pet, anything else a minion (`0x52fd30`'s title test).
        ("UnitIsPet", |_, f, _| is_player(f.owner) && f.creature_type == 1),
        ("UnitIsOtherPlayersPet", |_, f, me| is_player(f.owner) && f.owner != me),
    ];
    for (name, test) in tests {
        g.set(
            name,
            lua.create_function(move |lua, unit: Value| {
                Ok(unit_facts(lua, &unit)?.is_some_and(|(guid, f)| test(guid, &f, player_guid(lua))))
            })?,
        )?;
    }
    g.set(
        "UnitOwnerGUID",
        lua.create_function(|lua, unit: Value| {
            Ok(unit_facts(lua, &unit)?.filter(|(_, f)| f.owner != 0).map(|(_, f)| format!("0x{:016X}", f.owner)))
        })?,
    )?;
    let needs_unit = |lua: &Lua, unit: &Value, usage: &'static str| match c_string(lua, unit) {
        Some(_) => unit_facts(lua, unit),
        None => Err(mlua::Error::runtime(usage)),
    };
    g.set(
        "UnitFacing",
        lua.create_function(move |lua, unit: Value| {
            Ok(needs_unit(lua, &unit, "Usage: UnitFacing(\"unit\")")?.map(|(_, f)| f64::from(f.facing)))
        })?,
    )?;
    g.set(
        "UnitCreatureFamilyID",
        lua.create_function(move |lua, unit: Value| {
            let f = needs_unit(lua, &unit, "Usage: UnitCreatureFamilyID(\"unit\")")?;
            Ok(f.map(|(_, f)| f.family).filter(|&f| f != 0))
        })?,
    )?;
    g.set(
        "IsUnitUntargetable",
        lua.create_function(move |lua, unit: Value| {
            let f = needs_unit(lua, &unit, "Usage: IsUnitUntargetable(\"unit\")")?;
            Ok(f.is_some_and(|(guid, f)| is_player(guid) && f.flags & NOT_SELECTABLE != 0))
        })?,
    )?;
    for (name, object, usage) in [
        ("ClosestUnitPosition", false, "Usage: ClosestUnitPosition(creatureID)"),
        ("ClosestGameObjectPosition", true, "Usage: ClosestGameObjectPosition(gameObjectID)"),
    ] {
        g.set(
            name,
            lua.create_function(move |lua, id: Value| {
                let Some(n) = is_number(lua, id) else { return Err(mlua::Error::runtime(usage)) };
                let entry = if n.is_finite() { as_id(n as i64) } else { 0 };
                let at = (entry != 0).then(|| ask(lua, &ClosestNow { entry, object }).flatten()).flatten();
                Ok(match at {
                    Some((x, y, d)) => MultiValue::from_iter([f64::from(x), f64::from(y), d].map(Value::Number)),
                    None => MultiValue::new(),
                })
            })?,
        )?;
    }
    let info = namespace(lua, "C_CreatureInfo")?;
    info.set(
        "GetCreatureInfoByID",
        lua.create_function(|lua, id: Value| {
            let id = id_arg(lua, &id);
            let Some((name, sub, [kind, family, rank, display])) =
                (id != 0).then(|| ask(lua, &CreatureRecordNow(id)).flatten()).flatten()
            else {
                return Ok(None);
            };
            let t = lua.create_table()?;
            t.set("creatureID", id)?;
            t.set("name", name)?;
            t.set("subName", sub)?;
            t.set("type", kind)?;
            t.set("family", family)?;
            t.set("rank", rank)?;
            t.set("displayID", display)?;
            Ok(Some(t))
        })?,
    )?;
    info.set(
        "GetCreatureFamilyInfo",
        lua.create_function(|lua, id: Value| {
            let id = id_arg(lua, &id);
            let rows = ask(lua, &FamiliesNow).unwrap_or_default();
            let Some((id, name, icon)) = rows.into_iter().find(|r| r.0 == id) else { return Ok(None) };
            let t = lua.create_table()?;
            t.set("id", id)?;
            t.set("name", name)?;
            t.set("iconFile", icon)?;
            Ok(Some(t))
        })?,
    )?;
    info.set(
        "GetCreatureFamilyIDs",
        lua.create_function(|lua, ()| {
            lua.create_sequence_from(ask(lua, &FamiliesNow).unwrap_or_default().into_iter().map(|r| r.0))
        })?,
    )?;
    info.set(
        "GetCreatureTypeInfo",
        lua.create_function(|lua, id: Value| {
            let id = id_arg(lua, &id);
            let rows = ask(lua, &TypesNow).unwrap_or_default();
            let Some((id, name)) = rows.into_iter().find(|r| r.0 == id) else { return Ok(None) };
            let t = lua.create_table()?;
            t.set("id", id)?;
            t.set("name", name)?;
            Ok(Some(t))
        })?,
    )?;
    info.set(
        "GetCreatureTypeIDs",
        lua.create_function(|lua, ()| {
            lua.create_sequence_from(ask(lua, &TypesNow).unwrap_or_default().into_iter().map(|r| r.0))
        })?,
    )?;
    Ok(())
}

fn install_talk(lua: &Lua) -> mlua::Result<()> {
    // __classicapi_talk() -> kind, text, options {index, icon, label}, quests {id, title, level, active, complete}
    lua.globals().set(
        "__classicapi_talk",
        lua.create_function(|lua, ()| {
            let t = ask(lua, &TalkNow).unwrap_or_default();
            let options = lua.create_table()?;
            for (index, icon, label) in t.options {
                options.raw_push(lua.create_sequence_from([
                    Value::Integer(i64::from(index)),
                    Value::Integer(i64::from(icon)),
                    Value::String(lua.create_string(label)?),
                ])?)?;
            }
            let quests = lua.create_table()?;
            for q in t.quests {
                quests.raw_push(lua.create_sequence_from([
                    Value::Integer(i64::from(q.id)),
                    Value::String(lua.create_string(q.title)?),
                    Value::Integer(i64::from(q.level)),
                    Value::Boolean(q.active),
                    Value::Boolean(q.complete),
                    Value::Integer(i64::from(q.info)),
                ])?)?;
            }
            Ok((t.kind, t.text, options, quests))
        })?,
    )
}

fn install_rows(lua: &Lua) -> mlua::Result<()> {
    use crate::script::Model;
    let g = lua.globals();
    // __classicapi_item_object(guid) -> flags, enchant id, ms left or nil, charges
    g.set(
        "__classicapi_item_object",
        lua.create_function(|lua, guid: String| {
            let guid = u64::from_str_radix(guid.trim_start_matches("0x"), 16).unwrap_or(0);
            Ok(ask(lua, &ItemObjectNow(guid)).unwrap_or_default())
        })?,
    )?;
    // __classicapi_buyback(slot) -> item id
    g.set(
        "__classicapi_buyback",
        lua.create_function(|lua, slot: usize| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let row = slot.checked_sub(1).and_then(|i| crate::script::merchant::buyback_row(lua, &model, i));
            Ok(row.map(|r| r.item_id))
        })?,
    )?;
    // __classicapi_merchant_id(slot): the vendor row's item, its data loaded or not.
    g.set(
        "__classicapi_merchant_id",
        lua.create_function(|lua, slot: usize| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(slot.checked_sub(1).and_then(|i| crate::script::merchant::row(lua, &model, i)).map(|r| r.item_id))
        })?,
    )?;
    // __classicapi_row_spell(kind, index): the spell of a trade skill ("t"), craft ("c") or
    // tradeskill trainer ("s") row.
    g.set(
        "__classicapi_row_spell",
        lua.create_function(|lua, (kind, index): (String, usize)| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(match kind.as_str() {
                "t" => crate::script::tradeskill::recipe_at(&model, index).map(|r| r.spell_id),
                "c" => crate::script::craft::recipe(&model, index).map(|r| r.spell_id),
                _ => model
                    .trainer
                    .as_ref()
                    .filter(|t| t.trainer_type == 2)
                    .and_then(|_| crate::script::trainer::service(&model, index))
                    .map(|s| s.spell_id),
            })
        })?,
    )?;
    // __classicapi_made_item(trainer spell): the item made by the spell it teaches.
    g.set(
        "__classicapi_made_item",
        lua.create_function(|_, id: u32| {
            const LEARN_SPELL: u32 = 36;
            const CREATE_ITEM: u32 = 24;
            let taught = row(id).and_then(|r| {
                (0..3).find(|&i| r.effects[i] == LEARN_SPELL).map(|i| r.trigger_spells[i])
            });
            Ok(taught.and_then(row).and_then(|r| {
                (0..3).find(|&i| r.effects[i] == CREATE_ITEM && r.created[i] != 0).map(|i| r.created[i])
            }))
        })?,
    )?;
    // __classicapi_is_tradespell(spell)
    g.set(
        "__classicapi_is_tradespell",
        lua.create_function(|_, id: u32| Ok(row(id).is_some_and(|r| r.attributes & 0x20 != 0)))?,
    )?;
    g.set(
        "__classicapi_cursor_place",
        lua.create_function(|lua, ()| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(match &model.cursor {
                Some(crate::script::cursor::CursorPayload::Item(i)) => guid_text(i.guid),
                _ => None,
            })
        })?,
    )?;
    Ok(())
}

fn guid_text(guid: u64) -> Option<String> {
    (guid != 0).then(|| format!("0x{guid:016X}"))
}

/// The reads `lua/more2.lua` is built on.
fn install_facts(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_unit(unit) -> flags, power slot, lootable, max power 1..5; nothing out of view.
    g.set(
        "__classicapi_unit",
        lua.create_function(|lua, unit: Value| {
            let Some((_, f)) = unit_facts(lua, &unit)? else { return Ok(MultiValue::new()) };
            let head = [
                Value::Integer(i64::from(f.flags)),
                Value::Integer(i64::from(f.power_slot)),
                Value::Boolean(f.lootable),
            ];
            Ok(MultiValue::from_iter(
                head.into_iter().chain(f.max_power.map(|p| Value::Integer(i64::from(p)))),
            ))
        })?,
    )?;
    g.set(
        "__classicapi_nearby_loot",
        lua.create_function(|lua, ()| {
            let guids = ask(lua, &NearbyLootNow).unwrap_or_default();
            lua.create_sequence_from(guids.into_iter().map(|g| format!("0x{g:016X}")))
        })?,
    )?;
    // __classicapi_talent_row(classID, tab, index) -> talentID, rank spells...
    g.set(
        "__classicapi_talent_row",
        lua.create_function(|lua, (class, tab, index): (u32, usize, usize)| {
            let row = ask(lua, &TalentRowNow { class, tab, index }).flatten();
            Ok(MultiValue::from_iter(row.into_iter().flat_map(|(id, ranks)| {
                std::iter::once(id).chain(ranks).map(|n| Value::Integer(i64::from(n)))
            })))
        })?,
    )?;
    g.set(
        "__classicapi_talent_line",
        lua.create_function(|lua, id: u32| Ok(id != 0 && ask(lua, &TalentLineNow(id)).unwrap_or(false)))?,
    )?;
    g.set(
        "__classicapi_language",
        lua.create_function(|lua, id: u32| Ok(ask(lua, &LanguageNow(id)).flatten()))?,
    )?;
    g.set(
        "__classicapi_marks",
        lua.create_function(|lua, ()| {
            let marks = ask(lua, &MarksNow).unwrap_or_default();
            lua.create_sequence_from(marks.map(|g| if g == 0 { String::new() } else { format!("0x{g:016X}") }))
        })?,
    )?;
    g.set(
        "__classicapi_self",
        lua.create_function(|lua, ()| Ok(ask(lua, &SelfNow).unwrap_or_default()))?,
    )?;
    g.set(
        "__classicapi_skill_line",
        lua.create_function(|lua, id: u32| {
            let (name, rank) = ask(lua, &SkillLineNow(id)).unwrap_or_default();
            let (r, m, b) = rank.map_or((None, None, None), |(r, m, b)| (Some(r), Some(m), Some(b)));
            Ok((name, r, m, b))
        })?,
    )?;
    g.set(
        "__classicapi_spell_line",
        lua.create_function(|lua, id: u32| Ok(ask(lua, &SpellLineNow(id)).unwrap_or(0)))?,
    )?;
    Ok(())
}

/// `CalculateStringEditDistance`: the Levenshtein distance over bytes, `None` once the shorter
/// string has 256 or more.
fn edit_distance(a: &[u8], b: &[u8]) -> Option<usize> {
    if a.is_empty() || b.is_empty() {
        return Some(a.len() + b.len());
    }
    let (long, short) = if b.len() > a.len() { (b, a) } else { (a, b) };
    if short.len() >= 256 {
        return None;
    }
    let mut prev: Vec<usize> = (0..=short.len()).collect();
    for (i, x) in long.iter().enumerate() {
        let mut curr = vec![i + 1];
        for (j, y) in short.iter().enumerate() {
            curr.push((prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + usize::from(x != y)));
        }
        prev = curr;
    }
    prev.last().copied()
}

/// The bytes of a Lua string argument (a number reads as its text) up to the first NUL.
fn c_string(lua: &Lua, v: &Value) -> Option<Vec<u8>> {
    let s = match v {
        Value::String(s) => s.as_bytes().to_vec(),
        Value::Integer(_) | Value::Number(_) => lua.coerce_string(v.clone()).ok()??.as_bytes().to_vec(),
        _ => return None,
    };
    let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
    Some(s[..end].to_vec())
}

/// `DecodeHex`: the pairs up to the first that is not hex, NULs for the rest.
fn decode_hex(src: &[u8]) -> Vec<u8> {
    let nibble = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = vec![0; src.len() / 2];
    for (o, p) in out.iter_mut().zip(src.chunks_exact(2)) {
        let (Some(hi), Some(lo)) = (nibble(p[0]), nibble(p[1])) else { break };
        *o = hi << 4 | lo;
    }
    out
}

/// `Spell::AutoAttack::IsRanged`: `AttributesEx2`'s auto-repeat bit.
fn ranged_auto(id: u32) -> bool {
    row(id).is_some_and(|r| r.attributes_ex2 & 0x20 != 0)
}

/// `Spell::IsSelfBuff`: every effect aims at nothing or the caster, and there is one.
fn self_buff(id: u32) -> bool {
    let Some(r) = row(id) else { return false };
    let mut any = false;
    for i in 0..3 {
        if r.effects[i] == 0 {
            continue;
        }
        any = true;
        if r.targets_a[i] > 1 || r.targets_b[i] > 1 {
            return false;
        }
    }
    any
}

/// The spell id of a number argument, 0 for anything else.
fn id_arg(lua: &Lua, v: &Value) -> u32 {
    is_number(lua, v.clone()).filter(|n| n.is_finite()).map_or(0, |n| as_id(n as i64))
}

/// `Table::Border::Find`, the length 5.1's `#` answers.
const BORDER: NativeFn = |vm, nargs| {
    let v = vm.args(nargs).first().copied().unwrap_or(mlua::benilla_lua::Value::Nil);
    let n = match v.unpack() {
        V::Table(t) => vm.heap.table(t).length(),
        _ => 0,
    };
    vm.push(mlua::benilla_lua::Value::Num(n as f64));
    Ok(1)
};

fn namespace(lua: &Lua, name: &str) -> mlua::Result<Table> {
    Ok(match lua.globals().get::<Value>(name)? {
        Value::Table(t) => t,
        _ => {
            let t = lua.create_table()?;
            lua.globals().set(name, t.clone())?;
            t
        }
    })
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set("__classicapi_border", lua.create_native("__classicapi_border", BORDER)?)?;
    g.set(
        "__classicapi_realm_clock",
        lua.create_function(|lua, ()| {
            let (realm, server) = ask(lua, &ClocksNow).unwrap_or_default();
            Ok((realm.map(|n| n as f64), server.map(|n| n as f64)))
        })?,
    )?;
    // __classicapi_cvar(name) -> value, default, readOnly; nothing for no such CVar.
    g.set(
        "__classicapi_cvar",
        lua.create_function(|lua, name: mlua::String| {
            let key = String::from_utf8_lossy(&name.as_bytes()).to_ascii_lowercase();
            let (value, default, read_only) = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let Some(slot) = model.cvars.get(&key) else { return Ok(MultiValue::new()) };
                (slot.value.clone(), slot.default.clone(), model.cvars_read_only.contains(&key))
            };
            Ok(MultiValue::from_iter([
                Value::String(lua.create_string(value)?),
                Value::String(lua.create_string(default)?),
                Value::Boolean(read_only),
            ]))
        })?,
    )?;
    // The value of a character cvar is kept with the character (`CVar::Character::Is`).
    g.set(
        "__classicapi_cvar_is_character",
        lua.create_function(|_, name: String| {
            Ok(super::items::CHAR_CVARS.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)))
        })?,
    )?;
    g.set(
        "CalculateStringEditDistance",
        lua.create_function(|lua, (a, b): (Value, Value)| {
            let (Some(a), Some(b)) = (c_string(lua, &a), c_string(lua, &b)) else { return Ok(None) };
            Ok(edit_distance(&a, &b).map(|n| n as f64))
        })?,
    )?;

    let enc = namespace(lua, "C_EncodingUtil")?;
    enc.set(
        "EncodeHex",
        lua.create_function(|lua, src: Value| {
            let bytes = match &src {
                Value::String(s) => s.as_bytes().to_vec(),
                Value::Integer(_) | Value::Number(_) => c_string(lua, &src).unwrap_or_default(),
                _ => {
                    return Err(mlua::Error::runtime(
                        "bad argument #1 to `EncodeHex' (Usage: local output = C_EncodingUtil.EncodeHex(source))",
                    ))
                }
            };
            Ok(bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
        })?,
    )?;
    enc.set(
        "DecodeHex",
        lua.create_function(|lua, src: Value| {
            let Some(src) = c_string(lua, &src) else {
                return Err(mlua::Error::runtime(
                    "bad argument #1 to `DecodeHex' (Usage: local output = C_EncodingUtil.DecodeHex(source))",
                ));
            };
            if src.len() % 2 != 0 {
                return Err(mlua::Error::runtime(
                    "attempted to decode a string that does not have an even number of bytes",
                ));
            }
            lua.create_string(decode_hex(&src))
        })?,
    )?;

    install_units(lua)?;
    install_facts(lua)?;
    install_talk(lua)?;
    install_rows(lua)?;
    let spell = namespace(lua, "C_Spell")?;
    spell.set(
        "IsRangedAutoAttackSpell",
        lua.create_function(|lua, id: Value| Ok(ranged_auto(id_arg(lua, &id))))?,
    )?;
    // `Combat::Swing::ResetsSwing`: InterruptFlags 0x8 without AttributesEx2 0x20000.
    spell.set(
        "ResetsMeleeSwing",
        lua.create_function(|lua, v: Value| {
            let r = row(resolve_spell_id(lua, &v));
            Ok(r.is_some_and(|r| r.interrupt_flags & 0x8 != 0 && r.attributes_ex2 & 0x2_0000 == 0))
        })?,
    )?;
    spell.set("IsSelfBuff", lua.create_function(|lua, id: Value| Ok(self_buff(id_arg(lua, &id))))?)?;
    spell.set(
        "GetSpellDispelType",
        lua.create_function(|lua, v: Value| Ok(row(resolve_spell_id(lua, &v)).map_or(0, |r| r.dispel)))?,
    )?;
    // The in-flight cast, the queued one, or the player's channel.
    spell.set(
        "IsCurrentSpell",
        lua.create_function(|lua, v: Value| {
            let id = resolve_spell_id(lua, &v);
            if id == 0 {
                return Ok(false);
            }
            let view = crate::script::action::cast_view(lua);
            Ok(view.slot == Some(id) || ask(lua, &ChannelNow) == Some(id))
        })?,
    )?;
    // __classicapi_reagents(spell) -> item, count, ...: what one cast consumes.
    g.set(
        "__classicapi_reagents",
        lua.create_function(|_, id: u32| {
            Ok(MultiValue::from_iter(
                row(id)
                    .map(|r| r.reagents.as_slice())
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|&(item, n)| [Value::Integer(i64::from(item)), Value::Integer(i64::from(n))]),
            ))
        })?,
    )?;
    g.set(
        "__classicapi_resolve_spell",
        lua.create_function(|lua, v: Value| Ok(resolve_spell_id(lua, &v)))?,
    )?;
    g.set(
        "__classicapi_book_spell",
        lua.create_function(|lua, (slot, pet): (Value, bool)| {
            let slot = is_number(lua, slot).filter(|n| n.is_finite()).map_or(0, |n| n as i64);
            Ok(book_slot_id(lua, slot, pet))
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_distance_counts_single_byte_edits() {
        assert_eq!(edit_distance(b"kitten", b"sitting"), Some(3));
        assert_eq!(edit_distance(b"", b"abc"), Some(3));
        assert_eq!(edit_distance(b"same", b"same"), Some(0));
        assert_eq!(edit_distance(&[b'a'; 300], &[b'b'; 256]), None);
        assert_eq!(edit_distance(&[b'a'; 300], b"a"), Some(299));
    }

    #[test]
    fn hex_stops_at_the_first_bad_pair() {
        assert_eq!(decode_hex(b"48695A"), b"HiZ");
        assert_eq!(decode_hex(b"48zz49"), b"H\0\0");
    }
}
