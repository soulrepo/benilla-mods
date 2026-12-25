//! ClassicAPI's plain functions that act on the world: looting, posting auctions, targeting by
//! direction, swimming up and down, centering the camera. Their Lua half is `ui/lua/last.lua`.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;

use mlua::{Lua, Value};

use crate::script::live::{ask, LiveQuery};
use crate::script::protected::{self, Tag};
use crate::script::{calls, CameraViewRequest, ContainerMove, ItemCall, Model, NearestMode, ScriptCall};

/// Whether the selection is one the game holds loosely (`IsTargetLoose`).
pub struct LooseNow;
impl LiveQuery for LooseNow {
    type Answer = bool;
}

/// Whether a unit's loot can be asked for now (`Loot::Request::Send`), and whether its window is
/// the one open.
pub struct LootNow(pub u64);
impl LiveQuery for LootNow {
    type Answer = (bool, bool);
}

/// Whether an auctioneer is being talked to.
pub struct AuctionOpenNow;
impl LiveQuery for AuctionOpenNow {
    type Answer = bool;
}

/// What the loot functions ask for: a unit, and the one item to take of it.
pub static LOOT: Mutex<Vec<(u64, Option<u32>)>> = Mutex::new(Vec::new());
/// Whether `LootUnitItem` waits for a window.
pub static LOOT_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// `C_Item.UseAtUnit`: the unit the armed ground reticle goes down at, 0 for the cursor.
pub static CAST_AT_UNIT: AtomicU64 = AtomicU64::new(0);
/// The ascend and descend commands held, bits 1 and 2.
pub static VERTICAL: AtomicU8 = AtomicU8::new(0);
/// `TargetDirectionFinished` was called.
pub static DIRECTION_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A guid argument, as `Guid::Parse` reads it.
fn guid_arg(v: &Value) -> Option<u64> {
    let Value::String(s) = v else { return None };
    let s = s.to_str().ok()?.to_string();
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(&s);
    u64::from_str_radix(hex, 16).ok().filter(|g| *g != 0)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    VERTICAL.store(0, Relaxed);
    DIRECTION_DONE.store(true, Relaxed);
    LOOT_BUSY.store(false, Relaxed);
    if let Ok(mut i) = crate::script::nameplate::OCTO_HIT_INSETS.write() {
        *i = Default::default();
    }
    let g = lua.globals();
    // __classicapi_direction(friend, facing, angle)
    g.set(
        "__classicapi_direction",
        lua.create_function(|lua, (friend, facing, angle): (bool, f32, f32)| {
            if !protected::gate(lua, Tag::TARGET) {
                return Ok(());
            }
            let mode = NearestMode::OctoDirection { friend, facing: facing.to_bits(), angle: angle.to_bits() };
            let may_cast = protected::select_may_cast(lua);
            calls::submit(lua, ScriptCall::TargetNearest { mode, reverse: false, may_cast })
        })?,
    )?;
    g.set("TargetDirectionFinished", lua.create_function(|_, _: mlua::MultiValue| {
        DIRECTION_DONE.store(true, Relaxed);
        Ok(())
    })?)?;
    g.set("CenterCamera", lua.create_function(|lua, _: mlua::MultiValue| {
        calls::submit(lua, ScriptCall::CameraView(CameraViewRequest::OctoCenter))
    })?)?;
    g.set("IsTargetLoose", lua.create_function(|lua, _: mlua::MultiValue| {
        Ok(ask(lua, &LooseNow).unwrap_or(false))
    })?)?;
    // __classicapi_vertical(bit, held)
    g.set("__classicapi_vertical", lua.create_function(|_, (bit, held): (u8, bool)| {
        if held {
            VERTICAL.fetch_or(bit, Relaxed);
        } else {
            VERTICAL.fetch_and(!bit, Relaxed);
        }
        Ok(())
    })?)?;
    // __classicapi_loot(guid[, itemID]) -> nil for no guid, else whether it was asked
    g.set("__classicapi_loot", lua.create_function(|lua, (guid, item): (Value, Option<u32>)| {
        let Some(guid) = guid_arg(&guid) else { return Ok(None) };
        if item.is_some() && LOOT_BUSY.load(Relaxed) {
            return Ok(Some(false));
        }
        let (can, open) = ask(lua, &LootNow(guid)).unwrap_or((false, false));
        if !can && !(open && item.is_some()) {
            return Ok(Some(false));
        }
        if item.is_some() {
            LOOT_BUSY.store(true, Relaxed);
        }
        if let Ok(mut q) = LOOT.lock() {
            q.push((guid, item));
        }
        Ok(Some(true))
    })?)?;
    // __classicapi_reticle_at(guid)
    g.set("__classicapi_reticle_at", lua.create_function(|_, guid: Value| {
        CAST_AT_UNIT.store(guid_arg(&guid).unwrap_or(0), Relaxed);
        Ok(())
    })?)?;
    // __classicapi_plate_insets(type[, left, right, top, bottom]) -> the four
    g.set("__classicapi_plate_insets", lua.create_function(|_, (kind, set): (i64, mlua::Variadic<f32>)| {
        let Ok(mut held) = crate::script::nameplate::OCTO_HIT_INSETS.write() else { return Ok((0.0, 0.0, 0.0, 0.0)) };
        let of = &mut held[usize::from(kind == 1)];
        if let [l, r, t, b] = set[..] {
            *of = [l, r, t, b];
        }
        Ok((of[0], of[1], of[2], of[3]))
    })?)?;
    // __classicapi_split(srcBag, srcSlot, dstBag, dstSlot, count)
    g.set("__classicapi_split", lua.create_function(|lua, (sb, ss, db, ds, n): (i64, u32, i64, u32, u32)| {
        crate::script::tick::verb(lua, |model| {
            model.item_call(ItemCall::Move(ContainerMove {
                src_bag: sb,
                src_slot: ss,
                dst_bag: db,
                dst_slot: ds,
                count: Some(n),
            }))
        });
        Ok(())
    })?)?;
    // __classicapi_auction_open()
    g.set("__classicapi_auction_open", lua.create_function(|lua, ()| {
        Ok(ask(lua, &AuctionOpenNow).unwrap_or(false))
    })?)?;
    // __classicapi_sell_slot(bag, slot): the auction's sell slot holds that stack
    g.set("__classicapi_sell_slot", lua.create_function(|lua, (bag, slot): (i64, u32)| {
        let held = {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            crate::script::held::held_slot(lua, &model, bag, slot).map(|s| (s.guid, s.item_id))
        };
        let Some((guid, item_id)) = held else { return Ok(false) };
        let mut model = lua.app_data_mut::<Model>().expect("model app_data");
        model.auction_sell_item = Some(crate::script::cursor::CursorItem {
            guid,
            bag,
            slot,
            item_id,
            item_class: None,
            texture: None,
            link: None,
            count: None,
            quality: None,
            equip_slots: Vec::new(),
            bar_placeable: false,
            consumable: false,
        });
        Ok(true)
    })?)?;
    Ok(())
}
