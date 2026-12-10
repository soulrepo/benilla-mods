//! The item template reads under ClassicAPI's `C_Item` (`item/*.cpp`): one table per cached item,
//! so the Lua half answers what upstream reads off the `ItemStats_C` record.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mlua::{Lua, Value};

use crate::script::Model;

/// `ITEM_SPELLTRIGGER_ON_USE`, `INVTYPE_AMMO`, `INVTYPE_THROWN`.
const TRIGGER_ON_USE: u32 = 0;
const INVTYPE_AMMO: u32 = 24;
const INVTYPE_THROWN: u32 = 25;

/// `C_Container.AutoStoreItem`'s crossings between the bank and the bags, `(bag, slot)` 1-based,
/// for the app to send as `CMSG_AUTOSTORE_BANK_ITEM` (which takes its direction from the source).
pub static BANK_STORES: Mutex<Vec<(i64, u32)>> = Mutex::new(Vec::new());

static SUBCLASS_FLAGS: OnceLock<HashMap<(u32, u32), u32>> = OnceLock::new();

/// Seat `ItemSubClass.dbc`'s `Flags` by (class, subclass) (the mod's `app/mod.rs`); once.
pub fn set_subclass_flags(flags: HashMap<(u32, u32), u32>) {
    let _ = SUBCLASS_FLAGS.set(flags);
}

/// `ITEMSUBCLASS_FLAG_NO_SEARCH_NAME`: the bag search skips the subclass's name.
const SUBCLASS_NO_SEARCH_NAME: u32 = 0x1;

/// 4.3.4's `ToLower` (`0x004E6930`): ASCII, Latin-1 0xC0..0xDE, Œ, Cyrillic.
fn to_lower(c: u16) -> u16 {
    if c.wrapping_sub(b'A' as u16) <= 25 || c.wrapping_sub(0xC0) <= 30 {
        return c + 32;
    }
    match c {
        0x152 => 0x153,
        0x401 => 0x451,
        c if c.wrapping_sub(0x410) <= 31 => c + 32,
        c => c,
    }
}

/// `Container::Search::Fold`: lowercased, then the locale's accent folding (æ, œ and ß become two
/// letters). `locale` is `GetLocale()`'s.
fn fold(text: &str, locale: &str) -> String {
    let mut out: Vec<u16> = Vec::with_capacity(text.len());
    for c in text.encode_utf16().take(511) {
        let c = to_lower(c);
        let c = match locale {
            "frFR" => match c {
                0xE0 | 0xE2 | 0xE4 => b'a' as u16,
                0xE6 => {
                    out.push(b'a' as u16);
                    b'e' as u16
                }
                0xE7 => b'c' as u16,
                0xE8..=0xEB => b'e' as u16,
                0xEE | 0xEF => b'i' as u16,
                0xF2 | 0xF3 | 0xF4 | 0xF6 => b'o' as u16,
                0x153 => {
                    out.push(b'o' as u16);
                    b'e' as u16
                }
                0xF9..=0xFC => b'u' as u16,
                c => c,
            },
            "deDE" if c == 0xDF => {
                out.push(b's' as u16);
                b's' as u16
            }
            "esES" | "esMX" => match c {
                0xE1 => b'a' as u16,
                0xE9 => b'e' as u16,
                0xED => b'i' as u16,
                0xF3 => b'o' as u16,
                0xFA | 0xFC => b'u' as u16,
                0xF1 => b'n' as u16,
                c => c,
            },
            "ruRU" if c == 0x451 => 0x435,
            _ => c,
        };
        out.push(c);
    }
    String::from_utf16_lossy(&out)
}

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
            r.set("subClassName", t.sub_class_display.clone())?;
            let sub_flags = SUBCLASS_FLAGS.get().and_then(|f| f.get(&(t.class, t.subclass))).copied().unwrap_or(0);
            r.set("subClassSearchable", sub_flags & SUBCLASS_NO_SEARCH_NAME == 0)?;
            Ok(Value::Table(r))
        })?,
    )?;
    // __classicapi_swap(srcBag, srcSlot, dstBag, dstSlot): the whole stack, as a bag drop sends it
    // (`Item::Swap::Containers`, which suppresses the bind question: bag slots never bind).
    lua.globals().set(
        "__classicapi_swap",
        lua.create_function(|lua, (sb, ss, db, ds): (i64, u32, i64, u32)| {
            crate::script::tick::verb(lua, |model| {
                model.item_call(crate::script::ItemCall::Move(crate::script::ContainerMove {
                    src_bag: sb,
                    src_slot: ss,
                    dst_bag: db,
                    dst_slot: ds,
                    count: None,
                }))
            });
            Ok(())
        })?,
    )?;
    // __classicapi_autostore(srcBag, srcSlot, dstBag): `CMSG_AUTOSTORE_BAG_ITEM` into a bag, the
    // server picking the slot; dstBag -1 (or a bank source) crosses the bank.
    lua.globals().set(
        "__classicapi_autostore",
        lua.create_function(|lua, (sb, ss, db, bank): (i64, u32, i64, bool)| {
            if bank {
                BANK_STORES.lock().unwrap().push((sb, ss));
                return Ok(());
            }
            crate::script::tick::verb(lua, |model| {
                model.item_call(crate::script::ItemCall::AutoStore(crate::script::BagAutoStore {
                    src_bag: sb,
                    src_slot: ss,
                    dst_bag: db,
                    count: None,
                }))
            });
            Ok(())
        })?,
    )?;
    // __classicapi_search_fold(text, locale): the bag search's case and accent folding.
    lua.globals().set(
        "__classicapi_search_fold",
        lua.create_function(|_, (text, locale): (mlua::String, Option<String>)| {
            Ok(fold(&text.to_string_lossy(), locale.as_deref().unwrap_or("")))
        })?,
    )?;
    Ok(())
}
