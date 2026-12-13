//! The record loads (`cache/QueryLoad.cpp`): items, creatures and game objects asked of the server
//! by the `RequestLoad*` functions and by the readers that miss, each answered by its event. The
//! queue itself is `app/loads.rs`.

use std::sync::Mutex;

use mlua::{Lua, Value};

use crate::script::live::{ask, LiveQuery};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Item,
    Creature,
    GameObject,
}

impl Kind {
    fn of(name: &str) -> Option<Self> {
        Some(match name {
            "item" => Self::Item,
            "creature" => Self::Creature,
            "object" => Self::GameObject,
            _ => return None,
        })
    }

    /// The event a request's answer fires.
    pub fn event(self) -> &'static str {
        match self {
            Self::Item => "ITEM_DATA_LOAD_RESULT",
            Self::Creature => "CREATURE_DATA_LOAD_RESULT",
            Self::GameObject => "GAMEOBJECT_DATA_LOAD_RESULT",
        }
    }
}

/// Ids to load, `true` for a request and `false` for a reader's miss (`Track`).
pub static WANT: Mutex<Vec<(Kind, u32, bool)>> = Mutex::new(Vec::new());

/// Whether the cache holds the record now: never asks.
pub struct LoadedNow(pub Kind, pub u32);

impl LiveQuery for LoadedNow {
    type Answer = bool;
}

/// A creature template's first display, `None` when it is not cached.
pub struct CreatureDisplayNow(pub u32);

impl LiveQuery for CreatureDisplayNow {
    type Answer = Option<u32>;
}

/// `(display, native display, the display is our race's, sheath)` of the player
/// (`player/Display.cpp`, `unit/Sheath.cpp`).
pub struct MyBodyNow;

impl LiveQuery for MyBodyNow {
    type Answer = Option<(u32, u32, bool, u8)>;
}

/// The map the player is on (`Map.dbc`'s ID), `None` before the world.
pub struct MapNow;

impl LiveQuery for MapNow {
    type Answer = Option<u32>;
}

/// Whether the VM's own copy of an item's template is in, which some readers still use: the item
/// events wait for it.
pub fn item_held(script: &crate::script::UiScript, id: u32) -> bool {
    script.model_ref().item_templates.contains_key(&id)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_load(kind, id, requested) -> true when the cache holds it already; else queued.
    g.set(
        "__classicapi_load",
        lua.create_function(|lua, (kind, id, requested): (String, u32, bool)| {
            let Some(kind) = Kind::of(&kind) else { return Ok(false) };
            if ask(lua, &LoadedNow(kind, id)).unwrap_or(false) {
                return Ok(true);
            }
            if let Ok(mut w) = WANT.lock() {
                w.push((kind, id, requested));
            }
            Ok(false)
        })?,
    )?;
    g.set(
        "__classicapi_body",
        lua.create_function(|lua, ()| {
            let (display, native, race, sheath) = ask(lua, &MyBodyNow).flatten().unwrap_or_default();
            Ok((display, native, race, sheath))
        })?,
    )?;
    // __classicapi_mount(spell) -> spellID, creature display | nil: a spell that mounts; its
    // creature is asked for when the cache misses it (`mount/Journal.cpp`).
    g.set(
        "__classicapi_mount",
        lua.create_function(|lua, (spell, want): (Value, bool)| {
            let id = super::spell::resolve_spell_id(lua, &spell);
            let Some(row) = super::spell::row(id).filter(|r| r.mount) else { return Ok((None, None)) };
            let creature = (row.auras.iter().find(|a| a.0 == 78)).map_or(0, |a| a.1).max(0) as u32;
            if !want || creature == 0 {
                return Ok((Some(id), None));
            }
            let display = ask(lua, &CreatureDisplayNow(creature)).flatten();
            if display.is_none() {
                if let Ok(mut w) = WANT.lock() {
                    w.push((Kind::Creature, creature, true));
                }
            }
            Ok((Some(id), display.filter(|&d| d != 0)))
        })?,
    )?;
    // __classicapi_spell_text(spell) -> spellID (nil for an unknown one), description | nil.
    g.set(
        "__classicapi_spell_text",
        lua.create_function(|lua, spell: Value| {
            let id = super::spell::resolve_spell_id(lua, &spell);
            if super::spell::row(id).is_none() {
                return Ok((None, None));
            }
            let view = ask(lua, &crate::script::SpellViewQuery { spell_id: id, pet: false });
            let text = view.and_then(|v| v.description.line(lua)).filter(|t| !t.is_empty());
            Ok((Some(id), text))
        })?,
    )?;
    g.set("__classicapi_map_id", lua.create_function(|lua, ()| Ok(ask(lua, &MapNow).flatten()))?)?;
    // __classicapi_set_bosses(guid1, ..., guid5): the `boss1`-`boss5` units, nil for none.
    g.set(
        "__classicapi_set_bosses",
        lua.create_function(|_, guids: mlua::Variadic<Value>| {
            let mut board = [0u64; 5];
            for (slot, g) in board.iter_mut().zip(guids.iter()) {
                if let Value::String(s) = g {
                    let s = s.to_string_lossy();
                    *slot = u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap_or(0);
                }
            }
            if let Ok(mut b) = crate::script::unit::OCTO_BOSSES.write() {
                *b = board;
            }
            Ok(())
        })?,
    )?;
    // __classicapi_bit(value, index[, set]) -> bool | the value with the bit written: a cvar's
    // value as an unsigned 64-bit field (`cvar/Bitfield.cpp`), a saturating leading number.
    g.set(
        "__classicapi_bit",
        lua.create_function(|lua, (value, index, set): (String, u32, Option<bool>)| {
            let v = leading(&value);
            let bit = 1u64 << index.clamp(1, 64).saturating_sub(1);
            Ok(match set {
                None => Value::Boolean(v & bit != 0),
                Some(on) => {
                    let v = if on { v | bit } else { v & !bit };
                    Value::String(lua.create_string(v.to_string())?)
                }
            })
        })?,
    )?;
    g.set(
        "__classicapi_cvar_read_only",
        lua.create_function(|lua, name: String| {
            let model = lua.app_data_ref::<crate::script::Model>().expect("model app_data");
            Ok(model.cvars_read_only.contains(&name.to_ascii_lowercase()))
        })?,
    )?;
    // GetCurrentKeyBoardFocus() -> the edit box that takes the keys, or nil.
    g.set(
        "GetCurrentKeyBoardFocus",
        lua.create_function(|lua, ()| {
            let id = {
                let mut model = lua.app_data_mut::<crate::script::Model>().expect("model app_data");
                (model.focused_editbox)
                    .filter(|&h| model.arena.frame(h).is_some())
                    .map(|h| model.frame_id(h))
            };
            id.map(|id| crate::script::object::frame_wrapper(lua, id)).transpose()
        })?,
    )?;
    // GetFramesRegisteredForEvent(event) -> each frame, in registration order.
    g.set(
        "GetFramesRegisteredForEvent",
        lua.create_function(|lua, event: Value| {
            let Value::String(event) = event else { return Ok(mlua::MultiValue::new()) };
            let event = event.to_str()?.to_string();
            let ids: Vec<u32> = {
                let mut model = lua.app_data_mut::<crate::script::Model>().expect("model app_data");
                let key = model.vm.event_key(&event).map(str::to_string);
                let frames = key.and_then(|k| model.event_to_frames.get(&k).cloned()).unwrap_or_default();
                frames
                    .into_iter()
                    .filter(|&h| model.arena.frame(h).is_some())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(|h| model.frame_id(h))
                    .collect()
            };
            ids.into_iter()
                .map(|id| crate::script::object::frame_wrapper(lua, id).map(Value::Table))
                .collect()
        })?,
    )
}

/// `ValueOf`: the value's leading decimal number, saturating at the type's end.
fn leading(s: &str) -> u64 {
    let mut v = 0u64;
    for d in s.trim_start_matches([' ', '\t']).bytes().take_while(u8::is_ascii_digit) {
        let d = u64::from(d - b'0');
        let Some(next) = v.checked_mul(10).and_then(|v| v.checked_add(d)) else { return u64::MAX };
        v = next;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cvars_bits_are_exact_to_the_64th() {
        assert_eq!(leading(" 12abc"), 12);
        assert_eq!(leading("nope"), 0);
        assert_eq!(leading("18446744073709551615"), u64::MAX);
        assert_eq!(leading("99999999999999999999"), u64::MAX);
    }

    #[test]
    fn the_bit_helper_writes_and_reads_the_top_bit() {
        let s = crate::script::UiScript::new().unwrap();
        let v: String = s.eval("return __classicapi_bit('1', 64, true)").unwrap();
        assert_eq!(v, "9223372036854775809");
        assert!(s.eval::<bool>(&format!("return __classicapi_bit('{v}', 64)")).unwrap());
        assert_eq!(s.eval::<String>(&format!("return __classicapi_bit('{v}', 64, false)")).unwrap(), "1");
    }
    fn lua_ok(body: &str) {
        let s = crate::script::UiScript::new().unwrap();
        if let Err(e) = s.run(body) {
            panic!("{e}");
        }
    }

    #[test]
    fn a_callback_runs_after_the_handlers_with_its_owner_and_the_values() {
        lua_ok(
            "local seen = {} \
             local cb = C_FunctionContainers.CreateCallback(function(owner, u, x) table.insert(seen, 'global ' .. tostring(owner) .. ' ' .. u .. ' ' .. x) end) \
             assert(RegisterEventCallback('minimap_ping', cb) == true) \
             local f = CreateFrame('Frame') \
             f:RegisterEventCallback('MINIMAP_PING', function(owner, u) table.insert(seen, 'frame ' .. tostring(owner == f) .. ' ' .. u) end) \
             f:RegisterUnitEventCallback('MINIMAP_PING', function() table.insert(seen, 'party1 only') end, 'PARTY1') \
             f:RegisterEvent('MINIMAP_PING') f:SetScript('OnEvent', function() table.insert(seen, 'handler') end) \
             __classicapi_fire('MINIMAP_PING', 'player', 0.5) \
             local got = table.concat(seen, ',') \
             assert(got == 'handler,global nil player 0.5,frame true player', got) \
             seen = {} __classicapi_fire('MINIMAP_PING', 'party1', 1) \
             assert(seen[table.getn(seen)] == 'party1 only' and seen[1] == 'handler', table.concat(seen, ',')) \
             f:UnregisterAllEvents() UnregisterEventCallback('MINIMAP_PING', cb) seen = {} \
             __classicapi_fire('MINIMAP_PING', 'party1', 1) \
             assert(table.getn(seen) == 0, table.concat(seen, ','))",
        );
    }

    #[test]
    fn a_container_invokes_until_it_is_cancelled_and_other_events_take_no_callback() {
        lua_ok(
            "local n = 0 \
             local c = C_FunctionContainers.CreateCallback(function(a, b) n = n + a + (b or 0) end) \
             c:Invoke(1, 2) c.note = 'x' assert(c.note == 'x') \
             assert(not pcall(function() c.Invoke = 1 end)) \
             assert(c:IsCancelled() == false) c:Cancel() assert(c:IsCancelled() == true) c:Invoke(5) assert(n == 3, n) \
             assert(string.find(tostring(c), '^LuaFunctionContainer: ')) \
             assert(not pcall(C_FunctionContainers.CreateCallback, 1)) \
             local ok, err = pcall(RegisterEventCallback, 'PLAYER_LOGIN', function() end) \
             assert(not ok and string.find(err, 'Attempt to register unknown event \"PLAYER_LOGIN\"', 1, true), err) \
             assert(not pcall(RegisterUnitEventCallback, 'COMBAT_LOG_EVENT', c, 'player')) \
             assert(C_EventUtils.IsCallbackEvent('COMBAT_LOG_EVENT') and not C_EventUtils.IsCallbackEvent('BAG_UPDATE'))",
        );
    }

    #[test]
    fn a_change_made_while_the_event_fires_waits_for_its_end() {
        lua_ok(
            "local n = 0 \
             local late = C_FunctionContainers.CreateCallback(function() n = n + 100 end) \
             RegisterEventCallback('MINIMAP_PING', function() n = n + 1 RegisterEventCallback('MINIMAP_PING', late) end) \
             __classicapi_fire('MINIMAP_PING', 'player') assert(n == 1, n) \
             __classicapi_fire('MINIMAP_PING', 'player') assert(n == 102, n)",
        );
    }

    #[test]
    fn the_small_readers_answer() {
        lua_ok(
            "local f1, f2 = CreateFrame('Frame'), CreateFrame('Frame') \
             f1:RegisterEvent('MINIMAP_PING') f2:RegisterEvent('MINIMAP_PING') \
             local a, b, c = GetFramesRegisteredForEvent('minimap_ping') assert(a == f1 and b == f2 and c == nil) \
             assert(GetFramesRegisteredForEvent('NO_SUCH_EVENT') == nil) \
             assert(GetCurrentKeyBoardFocus() == nil) \
             local e = CreateFrame('EditBox') e:SetFocus() assert(GetCurrentKeyBoardFocus() == e) e:ClearFocus() \
             local x, y = GetCursorDelta() assert(x == 0 and y == 0) \
             SetErrorCallstackHeight(2.7) assert(GetErrorCallstackHeight() == 2) SetErrorCallstackHeight(nil) assert(GetErrorCallstackHeight() == nil) \
             RegisterCVar('octoBits', '0') \
             assert(C_CVar.GetCVarBitfield('octoBits', 3) == false and C_CVar.SetCVarBitfield('octoBits', 3, true)) \
             assert(GetCVar('octoBits') == '4' and C_CVar.GetCVarBitfield('octoBits', 3) == true) \
             assert(C_CVar.GetCVarBitfield('octoBits', 65) == nil and C_CVar.SetCVarBitfield('octoBits', 0, true) == false) \
             assert(Enum.BindingSet.Current == 3 and GetSheathState() == 1 and C_PlayerInfo.GetDisplayID() == 0) \
             assert(C_MountJournal.GetMountFromSpell(0) == nil and C_Spell.DoesSpellExist(0) == false)",
        );
    }

    #[test]
    fn an_impossible_item_answers_its_request_at_once() {
        lua_ok(
            "local got = {} local f = CreateFrame('Frame') f:RegisterEvent('ITEM_DATA_LOAD_RESULT') \
             f:SetScript('OnEvent', function(_, _, id, ok) table.insert(got, id .. tostring(ok)) end) \
             C_Item.RequestLoadItemDataByID(0) assert(got[1] == '0false', got[1]) \
             C_Item.RequestLoadItemDataByID(7) assert(got[2] == nil)",
        );
        assert!(WANT.lock().unwrap().iter().any(|w| *w == (Kind::Item, 7, true)));
    }
}
