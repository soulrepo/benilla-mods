//! The action slots' words, the equipment sets on them and the cursor's contents
//! (`action/Info.cpp`, `equipmentset/Action.cpp`, `cursor/Info.cpp`, `cursor/Changed.cpp`), for
//! `lua/bars.lua` and `Util/EquipmentSets.lua`, which keeps the sets.

use std::sync::Mutex;

use mlua::{Function, Lua, MultiValue, Table, Value};

use crate::script::cursor::{self, CursorPayload};
use crate::script::tick::verb;
use crate::script::{live, macro_slot_id, Model, OctoSets, OCTO_KIND_SET, OCTO_SETS};

/// What the cursor held at the last `CURSOR_CHANGED`: what tells two contents apart, then
/// `Enum.UICursorType` and the id. It outlives a `/reload`, as the cursor does.
#[derive(Clone, Copy, Default, PartialEq)]
struct Held {
    guid: u64,
    kind: u32,
    id: u32,
}
static LAST: Mutex<Held> = Mutex::new(Held { guid: 0, kind: 0, id: 0 });

/// `Info::Current`.
fn held(model: &Model) -> Held {
    let of = |kind, id| Held { guid: 0, kind, id };
    match &model.cursor {
        None => Held::default(),
        Some(CursorPayload::Item(i)) => Held { guid: i.guid, ..of(1, i.item_id) },
        Some(CursorPayload::Action(a)) => of(1, a.action),
        Some(CursorPayload::Ammo(a)) => of(1, a.item_id),
        Some(CursorPayload::Money(m)) => of(2, m.copper),
        Some(CursorPayload::Spell(s)) => of(3, s.spell_id),
        Some(CursorPayload::PetAction(p)) => Held { guid: u64::from(p.packed), ..of(4, 0) },
        Some(CursorPayload::Merchant(m)) => of(5, m.row + 1),
        Some(CursorPayload::Macro(m)) => Held {
            guid: u64::from(m.id),
            ..of(7, model.macros.index_of_id(m.id).map_or(0, |i| i as u32))
        },
        Some(CursorPayload::StablePet(p)) => of(9, u32::from(p.slot) + 1),
        Some(CursorPayload::Set(s)) => of(12, s.id),
    }
}

fn set_info(lua: &Lua, set: u32) -> Option<(String, String)> {
    let f: Function = lua.globals().get("__classicapi_set_info").ok()?;
    let (name, icon): (Option<String>, Option<String>) = f.call(set).ok()?;
    name.zip(icon)
}

fn set_usable(lua: &Lua, set: u32) -> bool {
    let f: mlua::Result<Function> = lua.globals().get("__classicapi_set_usable");
    f.and_then(|f| f.call(set)).unwrap_or(false)
}

fn set_wear(lua: &Lua, set: u32) {
    if set_info(lua, set).is_some() {
        let args = vec![crate::script::ScriptValue::Int(i64::from(set))];
        crate::script::tick::fire_event_into(lua, "WEAR_EQUIPMENT_SET", args);
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    if let Ok(mut h) = OCTO_SETS.write() {
        *h = Some(OctoSets { info: set_info, usable: set_usable, wear: set_wear });
    }
    let g = lua.globals();
    // __classicapi_action_word(slot) -> "spell" | "macro" | "item" | "set", its id (a macro's
    // index); nothing for an empty slot or a macro that is gone.
    g.set(
        "__classicapi_action_word",
        lua.create_function(|lua, slot: u32| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let Some(a) = model.actions.get(&slot) else { return Ok((None, None)) };
            Ok(match (macro_slot_id(a.kind, a.action), a.kind & 0xf0) {
                (Some(id), _) => match model.macros.index_of_id(id) {
                    Some(i) => (Some("macro"), Some(i as u32)),
                    None => (None, None),
                },
                (_, 0x00) => (Some("spell"), Some(a.action)),
                (_, 0x80) => (Some("item"), Some(a.action)),
                (_, OCTO_KIND_SET) => (Some("set"), Some(a.action)),
                _ => (None, None),
            })
        })?,
    )?;
    // __classicapi_top_slot() -> the highest occupied slot, at least 120: what a walk of the slots
    // has to reach.
    g.set(
        "__classicapi_top_slot",
        lua.create_function(|lua, ()| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(model.actions.iter().map(|(&slot, _)| slot).max().unwrap_or(0).max(120))
        })?,
    )?;
    g.set(
        "__classicapi_pickup_set",
        lua.create_function(|lua, set: u32| {
            cursor::octo_pickup_set(lua, set);
            Ok(())
        })?,
    )?;
    // __classicapi_set_slots(set, repaint): the set's buttons signalled again, or cleared.
    g.set(
        "__classicapi_set_slots",
        lua.create_function(|lua, (set, repaint): (u32, bool)| {
            verb(lua, |model| cursor::octo_set_slots(model, repaint, |id| id == set));
            Ok(())
        })?,
    )?;
    // __classicapi_live_sets(ids): the buttons of every other set cleared.
    g.set(
        "__classicapi_live_sets",
        lua.create_function(|lua, ids: Table| {
            let ids: Vec<u32> = ids.sequence_values().collect::<mlua::Result<_>>()?;
            verb(lua, |model| cursor::octo_set_slots(model, false, |id| !ids.contains(&id)));
            Ok(())
        })?,
    )?;
    // __classicapi_cursor() -> Enum.UICursorType, id, a held bag item's link or a spell's slot in
    // the book; nothing for an empty cursor.
    g.set(
        "__classicapi_cursor",
        lua.create_function(|lua, ()| {
            let (now, link) = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let link = match &model.cursor {
                    Some(CursorPayload::Item(i)) => i.link.clone(),
                    _ => None,
                };
                (held(&model), link)
            };
            if now.kind == 0 {
                return Ok(MultiValue::new());
            }
            let third = match (now.kind, link) {
                (_, Some(link)) => Value::String(lua.create_string(&link)?),
                (3, _) => {
                    let book = live::ask(lua, &crate::script::spellbook::BookNow);
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    let slots = &book.as_ref().unwrap_or(&model.spellbook).slots;
                    let at = slots.iter().position(|s| s.spell_id == now.id);
                    Value::Integer(at.map_or(0, |i| i as i64 + 1))
                }
                _ => Value::Nil,
            };
            Ok(MultiValue::from_iter([
                Value::Integer(i64::from(now.kind)),
                Value::Integer(i64::from(now.id)),
                third,
            ]))
        })?,
    )?;
    // __classicapi_cursor_changed() -> new type, old type, old id, once per change.
    g.set(
        "__classicapi_cursor_changed",
        lua.create_function(|lua, ()| {
            let now = held(&lua.app_data_ref::<Model>().expect("model app_data"));
            let Ok(mut last) = LAST.lock() else { return Ok((None, 0, 0)) };
            if *last == now {
                return Ok((None, 0, 0));
            }
            let old = std::mem::replace(&mut *last, now);
            Ok((Some(now.kind), old.kind, old.id))
        })?,
    )?;
    Ok(())
}
