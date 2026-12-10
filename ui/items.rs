//! The item template reads under ClassicAPI's `C_Item` (`item/*.cpp`): one table per cached item,
//! so the Lua half answers what upstream reads off the `ItemStats_C` record.

use mlua::{Lua, Value};

use crate::script::Model;

/// `ITEM_SPELLTRIGGER_ON_USE`, `INVTYPE_AMMO`, `INVTYPE_THROWN`.
const TRIGGER_ON_USE: u32 = 0;
const INVTYPE_AMMO: u32 = 24;
const INVTYPE_THROWN: u32 = 25;

/// `Item::BagFamily::BitmaskForRecord`: the `BagFamily` id, or for a stock bag that shipped it
/// empty the id its class and subclass name, as a bit (`1 << (id - 1)`; 0 for none).
fn bag_family_mask(raw: u32, class: u32, subclass: u32) -> u32 {
    let id = match (raw, class, subclass) {
        (0, 1, 1) => 3, // Soul Bag: Soul Shards
        (0, 1, 2) => 6, // Herb Bag: Herbs
        (0, 1, 3) => 7, // Enchanting Bag: Enchanting Supplies
        (0, 1, 4) => 8, // Engineering Bag: Engineering Supplies
        (0, 11, 2) => 1, // Quiver: Arrows
        (0, 11, 3) => 2, // Ammo Pouch: Bullets
        (raw, _, _) => raw,
    };
    if id == 0 || id > 32 { 0 } else { 1 << (id - 1) }
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    // __classicapi_item_record(itemID[, warm]) -> table | nil: the cached template, or nil (and,
    // with `warm`, the template asked for, as `Item::Data::WarmCache`).
    lua.globals().set(
        "__classicapi_item_record",
        lua.create_function(|lua, (id, warm): (Value, Option<bool>)| {
            let id = match id {
                Value::Integer(i) => u32::try_from(i).ok(),
                Value::Number(n) if n >= 1.0 && n.is_finite() => Some(n as u32),
                _ => None,
            };
            let Some(id) = id.filter(|&i| i != 0 && i <= i32::MAX as u32) else { return Ok(Value::Nil) };
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            let Some(t) = model.item_templates.get(&id) else {
                if warm.unwrap_or(false) {
                    model.item_stat_reads.insert(id);
                }
                return Ok(Value::Nil);
            };
            let r = lua.create_table()?;
            r.set("stackable", t.stackable)?;
            r.set("sellPrice", t.sell_price)?;
            r.set("maxCount", t.max_count)?;
            r.set("itemSet", t.item_set)?;
            r.set("inventoryType", t.inventory_type)?;
            r.set("classID", t.class)?;
            r.set("subClassID", t.subclass)?;
            r.set("bonding", t.bonding)?;
            r.set("icon", t.icon.clone())?;
            // `FindOnUseSpellIDInRecord`: the first "Use:" spell.
            let on_use = t.spell_lines.iter().find(|l| l.trigger == TRIGGER_ON_USE && l.spell_id > 0);
            r.set("useSpell", on_use.map(|l| l.spell_id))?;
            // `Item::Consumable::IsConsumable`: ammo or thrown, or a "Use:" spell whose charges run
            // out (negative: the item is used up) or that takes reagents.
            let consumable = matches!(t.inventory_type, INVTYPE_AMMO | INVTYPE_THROWN)
                || t.spell_lines.iter().filter(|l| l.trigger == TRIGGER_ON_USE && l.spell_id != 0).any(|l| {
                    super::spell::row(l.spell_id).is_some_and(|s| {
                        l.charges < 0 || s.reagents.iter().any(|&(item, n)| item != 0 && n > 0)
                    })
                });
            r.set("consumable", consumable)?;
            r.set("bagFamily", bag_family_mask(t.bag_family, t.class, t.subclass))?;
            r.set("startQuest", t.start_quest)?;
            Ok(Value::Table(r))
        })?,
    )?;
    Ok(())
}
