//! ClassicAPI's `UnitSubName` and `C_NamePlate`'s plate lookups (`GetNamePlates`,
//! `GetNamePlateGUIDs`, `GetNamePlateForUnit`, `GetNamePlateForGUID`), over the core's unit
//! snapshot and nameplate pool; the plates' lifecycle events and `nameplateN` slots
//! (`nameplate/Events.cpp`), and the later clients' tokens every unit event also goes to
//! (`unit/TokenEvents.cpp`).

use std::sync::Mutex;

use mlua::{Lua, Table, Value};

use crate::script::unit::OCTO_PLATE_SLOTS;
use crate::script::ScriptValue;
use crate::widget::FrameHandle;

use crate::script::Model;

fn plate_frame(lua: &Lua, frame: crate::widget::FrameHandle) -> mlua::Result<Table> {
    let id = lua.app_data_mut::<Model>().expect("model app_data").frame_id(frame);
    crate::script::object::frame_wrapper(lua, id)
}

fn guid_of(lua: &Lua, token: &str) -> Option<u64> {
    if let Some(hex) = token.strip_prefix("0x").or_else(|| token.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).ok();
    }
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    crate::script::unit::guid_of(lua, &model, token).ok().flatten()
}

fn plate_for(lua: &Lua, guid: Option<u64>) -> mlua::Result<Option<Table>> {
    let Some(guid) = guid.filter(|g| *g != 0) else { return Ok(None) };
    // During its `NAME_PLATE_UNIT_REMOVED` the unit still answers with the plate it is losing
    // (`nameplate/Walk.h` `PlateBeingRemoved`).
    if let Some(frame) = being_removed(guid) {
        return plate_frame(lua, frame).map(Some);
    }
    let frame = {
        let model = lua.app_data_ref::<Model>().expect("model app_data");
        model.nameplates.octo_live().into_iter().find(|(_, g)| *g == guid).map(|(f, _)| f)
    };
    frame.map(|f| plate_frame(lua, f)).transpose()
}

const FRIENDLY: u32 = 0x10;
const NEUTRAL: u32 = 0x20;
const HOSTILE: u32 = 0x40;

/// The `COMBATLOG_OBJECT_*` word of the unit `token` names, its reaction only where the player can
/// attack it, and its raid mark (0 none); `None` where `UnitExists` answers nil.
fn log_flags(lua: &Lua, token: &str) -> Option<(u32, u8)> {
    use crate::script::unit::{presence_of, raid_target_of, read_object, unit_guid_of};
    use crate::script::{live, roster_read, RelationAnswer, RelationQuery};
    let model = lua.app_data_ref::<Model>().expect("model app_data");
    let (guid, seen) = presence_of(lua, &model, token).filter(|(_, p)| p.exists)?;
    let named = |t: &str| guid != 0 && unit_guid_of(lua, &model, t) == guid;
    let mut flags = if named("player") || named("pet") {
        0x1
    } else {
        let (party, raid) = match roster_read::live_membership(lua, guid) {
            Some(m) => (m.party, m.raid),
            None => (
                guid != 0 && model.unit_guids.party.contains(&guid),
                guid != 0 && model.party.raid.iter().any(|m| m.guid == guid),
            ),
        };
        if party {
            0x2
        } else if raid {
            0x4
        } else {
            0x8
        }
    };
    let me = unit_guid_of(lua, &model, "player");
    if me != 0
        && guid != 0
        && live::ask(lua, &RelationQuery::CanAttack(me, guid)) == Some(RelationAnswer::Flag(Some(true)))
    {
        flags |= HOSTILE;
    }
    let controlled =
        seen.is_player || read_object(lua, token, |_, o| o.player_controlled()).unwrap_or(false);
    flags |= if controlled { 0x100 } else { 0x200 };
    flags |= match (seen.is_player, controlled) {
        (true, _) => 0x400,
        (false, true) => 0x1000,
        (false, false) => 0x800,
    };
    if named("target") {
        flags |= 0x10000;
    }
    Some((flags, raid_target_of(lua, &model, token)))
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    // __classicapi_unit_event(frame, event, units...): RegisterUnitEvent's filter (no units
    // clears it); __classicapi_unit_event_clear(frame[, event]): Unregister*'s.
    lua.globals().set(
        "__classicapi_unit_event",
        lua.create_function(|lua, args: mlua::MultiValue| {
            let mut it = args.into_iter();
            let Some(mlua::Value::Table(frame)) = it.next() else { return Ok(()) };
            let Some(mlua::Value::String(event)) = it.next() else { return Ok(()) };
            let units: Vec<String> = it
                .filter_map(|v| match v {
                    mlua::Value::String(s) => Some(s.to_string_lossy().to_string()),
                    _ => None,
                })
                .collect();
            let h = crate::script::object::frame_handle_of(lua, &frame)?;
            let id = lua.app_data_mut::<crate::script::Model>().expect("model").frame_id(h);
            crate::script::tick::octo_unit_events_mut(|events| {
                let rows = events.entry(event.to_string_lossy().to_string()).or_default();
                if units.is_empty() {
                    rows.remove(&id);
                } else {
                    rows.insert(id, units);
                }
            });
            Ok(())
        })?,
    )?;
    // __classicapi_unit_event_units(event) -> unit, ...: every unit any frame's RegisterUnitEvent
    // named for `event`, each once (the units a polled event checks, Unit::PolledEvent).
    lua.globals().set(
        "__classicapi_unit_event_units",
        lua.create_function(|lua, event: String| {
            let mut out: Vec<String> = Vec::new();
            if let Ok(m) = crate::script::tick::OCTO_UNIT_EVENTS.read() {
                let rows = m.iter().filter(|(e, _)| e.eq_ignore_ascii_case(&event));
                for u in rows.flat_map(|(_, rows)| rows.values()).flatten() {
                    if !out.iter().any(|o| o.eq_ignore_ascii_case(u)) {
                        out.push(u.clone());
                    }
                }
            }
            let values = out
                .into_iter()
                .map(|u| lua.create_string(&u).map(mlua::Value::String))
                .collect::<mlua::Result<Vec<_>>>()?;
            Ok(mlua::MultiValue::from_iter(values))
        })?,
    )?;
    lua.globals().set(
        "__classicapi_unit_event_clear",
        lua.create_function(|lua, (frame, event): (mlua::Table, Option<String>)| {
            let h = crate::script::object::frame_handle_of(lua, &frame)?;
            let id = lua.app_data_mut::<crate::script::Model>().expect("model").frame_id(h);
            crate::script::tick::octo_unit_events_mut(|events| match event {
                Some(e) => {
                    if let Some(rows) = events.get_mut(&e) {
                        rows.remove(&id);
                    }
                }
                None => events.values_mut().for_each(|rows| {
                    rows.remove(&id);
                }),
            });
            Ok(())
        })?,
    )?;
    let g = lua.globals();
    // __classicapi_unit_flags(guid) -> flags, name, raidFlags: a combat log unit's
    // COMBATLOG_OBJECT_* word, its name and its raid target's bit; NONE for a unit nobody knows.
    let is_friend: mlua::Function = g.get("UnitIsFriend")?;
    let unit_name: mlua::Function = g.get("UnitName")?;
    g.set(
        "__classicapi_unit_flags",
        lua.create_function(move |lua, token: String| {
            let Some((flags, mark)) = log_flags(lua, &token) else {
                return Ok((f64::from(0x8000_0000u32), Value::Nil, Value::Nil));
            };
            let reaction = match flags & (HOSTILE | FRIENDLY) {
                0 => match is_friend.call::<Value>(("player", token.as_str()))? {
                    Value::Nil | Value::Boolean(false) => NEUTRAL,
                    _ => FRIENDLY,
                },
                _ => 0,
            };
            let name: Value = unit_name.call(token.as_str())?;
            let raid = if mark > 0 { 1i64 << (mark - 1) } else { 0 };
            Ok((f64::from(flags | reaction), name, Value::Integer(raid)))
        })?,
    )?;
    g.set(
        "UnitSubName",
        lua.create_function(|lua, token: String| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(crate::script::unit::view(lua, &model, &token).and_then(|u| u.subtitle.clone()))
        })?,
    )?;
    let ns: Table = match g.get::<Value>("C_NamePlate")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    ns.set(
        "GetNamePlates",
        lua.create_function(|lua, _: Option<Value>| {
            let live = lua.app_data_ref::<Model>().expect("model app_data").nameplates.octo_live();
            let out = lua.create_table()?;
            for (i, (frame, _)) in (1..).zip(live) {
                out.raw_set(i, plate_frame(lua, frame)?)?;
            }
            Ok(out)
        })?,
    )?;
    ns.set(
        "GetNamePlateGUIDs",
        lua.create_function(|lua, ()| {
            let live = lua.app_data_ref::<Model>().expect("model app_data").nameplates.octo_live();
            let out = lua.create_table()?;
            for (i, (_, guid)) in (1..).zip(live) {
                out.raw_set(i, format!("0x{guid:016X}"))?;
            }
            Ok(out)
        })?,
    )?;
    ns.set(
        "GetNamePlateForUnit",
        lua.create_function(|lua, token: Option<String>| {
            let guid = token.as_deref().and_then(|t| guid_of(lua, t));
            plate_for(lua, guid)
        })?,
    )?;
    ns.set(
        "GetNamePlateForGUID",
        lua.create_function(|lua, guid: Option<String>| {
            let guid = guid.as_deref().and_then(|t| guid_of(lua, t));
            plate_for(lua, guid)
        })?,
    )?;
    g.set("C_NamePlate", ns)?;

    Ok(())
}

/// The plate diff between ticks (`nameplate/Events.cpp`): last tick's bindings in pool order and
/// every plate frame `NAME_PLATE_CREATED` has introduced.
#[derive(Default)]
struct PlateDiff {
    last: Vec<(u64, FrameHandle)>,
    seen: Vec<FrameHandle>,
}

static DIFF: Mutex<Option<PlateDiff>> = Mutex::new(None);

/// The binding torn down while its `NAME_PLATE_UNIT_REMOVED` runs (`g_removingGuid`,
/// `g_removingPlate`), `None` at any other time.
static REMOVING: Mutex<Option<(u64, FrameHandle)>> = Mutex::new(None);

fn being_removed(guid: u64) -> Option<FrameHandle> {
    REMOVING.lock().ok().and_then(|r| *r).filter(|(g, _)| *g == guid).map(|(_, f)| f)
}

/// The registry mark of the VM the diff belongs to: a new VM (a `/reload`) starts the diff over,
/// so every shown plate is created and added again (`PrepareForReload`).
const VM_MARK: &str = "__classicapi_plate_diff";

/// `OnWorldTick`: walk the shown plates, fire `NAME_PLATE_UNIT_REMOVED` for each binding gone (or
/// released since the last tick) and free its slot, then `NAME_PLATE_CREATED` for each plate frame
/// never introduced and `NAME_PLATE_UNIT_ADDED` for each new binding, its slot the lowest free.
pub fn plate_tick(lua: &Lua) {
    let fresh_vm = !matches!(lua.named_registry_value::<Value>(VM_MARK), Ok(Value::Boolean(true)));
    if fresh_vm {
        let _ = lua.set_named_registry_value(VM_MARK, true);
        if let Ok(mut d) = DIFF.lock() {
            *d = Some(PlateDiff::default());
        }
        if let Ok(mut s) = OCTO_PLATE_SLOTS.write() {
            s.clear();
        }
    }
    let (current, released) = {
        let Some(mut model) = lua.app_data_mut::<Model>() else { return };
        let live: Vec<(u64, FrameHandle)> =
            model.nameplates.octo_live().into_iter().map(|(f, g)| (g, f)).collect();
        (live, model.nameplates.octo_take_released())
    };
    let Some(mut diff) = DIFF.lock().ok().and_then(|mut d| d.take()) else { return };
    let gone = |b: &(u64, FrameHandle)| !current.contains(b) || released.contains(b);

    for b in diff.last.iter().filter(|b| gone(b)) {
        let Some(slot) = OCTO_PLATE_SLOTS.read().ok().and_then(|s| s.iter().position(|g| *g == b.0))
        else {
            continue;
        };
        // The handler reaches the frame it is told about, unless the engine already bound the
        // frame to another unit.
        let still_ours = {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            model.nameplates.octo_plate_unit(b.1) == b.0
        };
        if still_ours {
            if let Ok(mut r) = REMOVING.lock() {
                *r = Some(*b);
            }
        }
        crate::script::tick::fire_event_into(
            lua,
            "NAME_PLATE_UNIT_REMOVED",
            vec![ScriptValue::Str(format!("nameplate{}", slot + 1))],
        );
        if let Ok(mut r) = REMOVING.lock() {
            *r = None;
        }
        if let Ok(mut s) = OCTO_PLATE_SLOTS.write() {
            if let Some(g) = s.get_mut(slot) {
                *g = 0;
            }
            while s.last() == Some(&0) {
                s.pop();
            }
        }
    }

    for b in &current {
        if !diff.seen.contains(&b.1) {
            diff.seen.push(b.1);
            crate::script::tick::fire_event_into(lua, "NAME_PLATE_CREATED", vec![ScriptValue::Frame(b.1)]);
        }
        if diff.last.contains(b) && !released.contains(b) {
            continue;
        }
        let slot = {
            let Ok(mut s) = OCTO_PLATE_SLOTS.write() else { continue };
            match s.iter().position(|g| *g == 0) {
                Some(i) => {
                    s[i] = b.0;
                    i
                }
                None => {
                    s.push(b.0);
                    s.len() - 1
                }
            }
        };
        crate::script::tick::fire_event_into(
            lua,
            "NAME_PLATE_UNIT_ADDED",
            vec![ScriptValue::Str(format!("nameplate{}", slot + 1))],
        );
    }

    diff.last = current;
    if let Ok(mut d) = DIFF.lock() {
        *d = Some(diff);
    }
}

/// `ListTokens`: the later clients' tokens of `guid` in the 3.80.2 client's unit-event order, then
/// ClassicAPI's extensions: `nameplateN`, `bossN`, `targettarget`, `focus`, `focustarget`,
/// `pettarget`, `markN`. Deviation: the soft-target tokens are left out, because only `UnitGUID`
/// answers them here and every other unit function would refuse the token an event handed it.
pub(crate) fn extra_tokens(lua: &Lua, guid: u64) -> Vec<String> {
    let mut out = Vec::new();
    if guid == 0 {
        return out;
    }
    if let Some(i) = OCTO_PLATE_SLOTS.read().ok().and_then(|s| s.iter().position(|g| *g == guid)) {
        out.push(format!("nameplate{}", i + 1));
    }
    if let Some(i) = crate::script::unit::OCTO_BOSSES.read().ok().and_then(|b| b.iter().position(|g| *g == guid)) {
        out.push(format!("boss{}", i + 1));
    }
    let names = |token: &str| -> bool {
        let Some(model) = lua.app_data_ref::<Model>() else { return false };
        crate::script::unit::guid_of(lua, &model, token).ok().flatten() == Some(guid)
    };
    let focus = crate::script::unit::FOCUS.read().map(|g| *g).unwrap_or(0);
    if names("targettarget") {
        out.push("targettarget".into());
    }
    if focus == guid && names("focus") {
        out.push("focus".into());
    }
    if focus != 0 && names("focustarget") {
        out.push("focustarget".into());
    }
    if names("pettarget") {
        out.push("pettarget".into());
    }
    if let Some(i) = crate::script::unit::RAID_MARKS.read().ok().and_then(|m| m.iter().position(|g| *g == guid)) {
        out.push(format!("mark{}", i + 1));
    }
    out
}

fn guid_arg(v: &Value) -> Option<u64> {
    let s = match v {
        Value::String(s) => s.to_str().ok()?.to_string(),
        _ => return None,
    };
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    u64::from_str_radix(hex, 16).ok()
}

pub(crate) fn install_tokens(lua: &Lua) -> mlua::Result<()> {
    if let Ok(mut h) = crate::script::inspect::OCTO_EXTRA_TOKENS.write() {
        *h = Some(extra_tokens);
    }
    // __classicapi_unit_tokens(guid) -> token, ...: every token naming the unit, the engine's
    // then the later clients' (`Unit::Identity::TokensForGUID`), for the unit events the Lua half
    // fires.
    lua.globals().set(
        "__classicapi_unit_tokens",
        lua.create_function(|lua, guid: Value| {
            let Some(guid) = guid_arg(&guid).filter(|g| *g != 0) else { return Ok(mlua::MultiValue::new()) };
            let tokens = crate::script::inspect::unit_tokens_in_vm(lua, guid);
            let values = tokens
                .iter()
                .map(|t| lua.create_string(t).map(Value::String))
                .collect::<mlua::Result<Vec<_>>>()?;
            Ok(mlua::MultiValue::from_iter(values))
        })?,
    )
}

#[cfg(test)]
mod tests {
    use crate::script::{ScriptValue, UiScript};

    /// A frame that named units hears the event for those alone, one that named none for every
    /// unit; a filter changed by a handler counts for the rest of its walk.
    #[test]
    fn a_unit_event_reaches_the_frames_that_named_its_unit() {
        const EVENT: &str = "UNIT_PET_TRAINING_POINTS";
        let mut s = UiScript::new().expect("a VM");
        s.run(
            r#"
            log = {}
            for i, name in ipairs({ "UfAll", "UfRaid", "UfPet" }) do
                local n = name
                local f = CreateFrame("Frame", n)
                f:RegisterEvent("UNIT_PET_TRAINING_POINTS")
                f:SetScript("OnEvent", function()
                    table.insert(log, n .. " " .. tostring(arg1))
                    if hook then hook(n) end
                end)
            end
            __classicapi_unit_event(UfRaid, "UNIT_PET_TRAINING_POINTS", "raid3", "PLAYER")
            __classicapi_unit_event(UfPet, "UNIT_PET_TRAINING_POINTS", "pet")
            "#,
        )
        .expect("fixtures");
        let heard = |s: &mut UiScript, unit: &str| -> Vec<String> {
            s.fire_event_str(EVENT, unit);
            let log = s.eval("local l = log log = {} return l").expect("the log");
            assert!(s.errors().is_empty(), "{:?}", s.errors());
            log
        };
        assert_eq!(heard(&mut s, "player"), ["UfAll player", "UfRaid player"]);
        assert_eq!(heard(&mut s, "raid3"), ["UfAll raid3", "UfRaid raid3"]);
        assert_eq!(heard(&mut s, "raid4"), ["UfAll raid4"]);

        s.run(
            r#"hook = function(n)
                if n == "UfAll" then
                    __classicapi_unit_event_clear(UfRaid)
                    __classicapi_unit_event(UfPet, "UNIT_PET_TRAINING_POINTS", "raid4")
                end
            end"#,
        )
        .expect("the hook");
        assert_eq!(heard(&mut s, "raid4"), ["UfAll raid4", "UfRaid raid4", "UfPet raid4"]);
        assert_eq!(heard(&mut s, "pet"), ["UfAll pet", "UfRaid pet"]);

        // An event with no unit is no unit's.
        s.fire_event(EVENT, vec![ScriptValue::Int(1)]);
        let n: i64 = s.eval("return table.getn(log)").expect("the count");
        assert_eq!(n, 3);
        s.run("__classicapi_unit_event_clear(UfPet) __classicapi_unit_event_clear(UfRaid)")
            .expect("cleared");
    }
}
