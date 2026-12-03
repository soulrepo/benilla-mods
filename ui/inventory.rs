//! The player's item objects as nampower reads the client's inventory (`item_scripts.cpp`,
//! `items.cpp`): each inventory slot's item fields, the equipped and bank bags' contents, the
//! bank's open state, and other players' visible items. The app half publishes [`INVENTORY`];
//! `ui/lua/scripts.lua` builds the API's tables from these primitives.

use std::collections::HashMap;
use std::sync::RwLock;

use mlua::{Lua, Table, Value};

/// One item object's fields, as `CreateItemInfoTable` reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inst {
    pub item_id: u32,
    pub stack_count: u32,
    pub duration: u32,
    /// The largest of the five charge counts, each made positive.
    pub spell_charges: i32,
    pub flags: u32,
    pub random_properties_id: u32,
    pub permanent_enchant_id: u32,
    pub temp_enchant_id: u32,
    pub temp_enchant_time_left_ms: u32,
    pub temp_enchant_charges: u32,
    pub durability: u32,
    pub max_durability: u32,
}

/// A worn item as other clients see it: entry, permanent and temporary enchant, suffix.
pub type Visible = (u32, u32, u32, u32);

#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub player: u64,
    /// The client's absolute inventory slots 0-112 (equipment, bags, pack, bank, bank bags,
    /// buyback, keyring).
    pub slots: Vec<Option<Inst>>,
    /// Bags 1-4 and bank bags 5-10 that exist: each slot's item.
    pub bags: HashMap<i32, Vec<Option<Inst>>>,
    pub bank_open: bool,
    pub ammo_id: u32,
    /// Players' visible items by guid, slots 0-18.
    pub visible: HashMap<u64, Vec<Option<Visible>>>,
}

pub static INVENTORY: RwLock<Option<Inventory>> = RwLock::new(None);

fn inst_table(lua: &Lua, i: &Inst) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("itemId", i.item_id)?;
    t.set("stackCount", i.stack_count)?;
    t.set("duration", i.duration)?;
    t.set("spellChargesRemaining", i.spell_charges)?;
    t.set("flags", i.flags)?;
    t.set("randomPropertiesId", i.random_properties_id)?;
    t.set("permanentEnchantId", i.permanent_enchant_id)?;
    t.set("tempEnchantId", i.temp_enchant_id)?;
    t.set("tempEnchantmentTimeLeftMs", i.temp_enchant_time_left_ms)?;
    t.set("tempEnchantmentCharges", i.temp_enchant_charges)?;
    t.set("durability", i.durability)?;
    t.set("maxDurability", i.max_durability)?;
    Ok(t)
}

fn parse_guid(v: &Value) -> Option<u64> {
    match v {
        Value::String(s) => {
            let s = s.to_str().ok()?;
            let h = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
            u64::from_str_radix(h, 16).ok()
        }
        Value::Integer(i) => Some(*i as u64),
        Value::Number(n) => Some(*n as u64),
        _ => None,
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __nampower_slot(absSlot) -> item table | nil
    g.set(
        "__nampower_slot",
        lua.create_function(|lua, slot: i64| {
            let inv = INVENTORY.read().map_err(|_| mlua::Error::runtime("inventory"))?;
            let hit = inv.as_ref().and_then(|i| usize::try_from(slot).ok().and_then(|s| i.slots.get(s).copied().flatten()));
            hit.map(|i| inst_table(lua, &i)).transpose()
        })?,
    )?;
    // __nampower_bag(bag) -> size | nil (no bag there)
    g.set(
        "__nampower_bag",
        lua.create_function(|_, bag: i32| {
            let inv = INVENTORY.read().map_err(|_| mlua::Error::runtime("inventory"))?;
            Ok(inv.as_ref().and_then(|i| i.bags.get(&bag)).map(Vec::len))
        })?,
    )?;
    // __nampower_bag_slot(bag, slot0) -> item table | nil
    g.set(
        "__nampower_bag_slot",
        lua.create_function(|lua, (bag, slot): (i32, i64)| {
            let inv = INVENTORY.read().map_err(|_| mlua::Error::runtime("inventory"))?;
            let hit = inv
                .as_ref()
                .and_then(|i| i.bags.get(&bag))
                .and_then(|b| usize::try_from(slot).ok().and_then(|s| b.get(s).copied().flatten()));
            hit.map(|i| inst_table(lua, &i)).transpose()
        })?,
    )?;
    // __nampower_inv_state() -> playerGuid ("0x..." | nil), bankOpen, ammoId
    g.set(
        "__nampower_inv_state",
        lua.create_function(|_, ()| {
            let inv = INVENTORY.read().map_err(|_| mlua::Error::runtime("inventory"))?;
            Ok(match inv.as_ref() {
                Some(i) if i.player != 0 => (Some(format!("0x{:016X}", i.player)), i.bank_open, i.ammo_id),
                _ => (None, false, 0),
            })
        })?,
    )?;
    // __nampower_visible(guid, slot0) -> itemId, permanentEnchantId, tempEnchantId,
    // randomPropertiesId | nil; known (false: no such player object)
    g.set(
        "__nampower_visible",
        lua.create_function(|lua, (guid, slot): (Value, i64)| {
            let inv = INVENTORY.read().map_err(|_| mlua::Error::runtime("inventory"))?;
            let Some(slots) = parse_guid(&guid).and_then(|g| inv.as_ref()?.visible.get(&g)) else {
                return Ok(Value::Boolean(false));
            };
            let Some(Some(v)) = usize::try_from(slot).ok().and_then(|s| slots.get(s).copied()) else {
                return Ok(Value::Nil);
            };
            let t = lua.create_table()?;
            t.set("itemId", v.0)?;
            t.set("permanentEnchantId", v.1)?;
            t.set("tempEnchantId", v.2)?;
            t.set("randomPropertiesId", v.3)?;
            Ok(Value::Table(t))
        })?,
    )?;
    Ok(())
}
