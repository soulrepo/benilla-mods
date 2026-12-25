//! The item template reads under ClassicAPI's `C_Item` (`item/*.cpp`): one table per cached item,
//! so the Lua half answers what upstream reads off the `ItemStats_C` record.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mlua::{Lua, Value};

use crate::script::Model;

/// `ITEM_SPELLTRIGGER_ON_USE`, `INVTYPE_AMMO`, `INVTYPE_THROWN`.
const TRIGGER_ON_USE: u32 = 0;
/// `ITEM_SPELLTRIGGER_ON_EQUIP`.
const TRIGGER_ON_EQUIP: u32 = 1;
const INVTYPE_AMMO: u32 = 24;
const INVTYPE_THROWN: u32 = 25;

/// The stack count of the item object `guid`; with `sold`, 0 for one that is not in the buyback.
pub struct StackCountNow {
    pub guid: u64,
    pub sold: bool,
}

impl crate::script::live::LiveQuery for StackCountNow {
    type Answer = u32;
}

/// `C_Container.AutoStoreItem`'s crossings between the bank and the bags, `(bag, slot)` 1-based,
/// for the app to send as `CMSG_AUTOSTORE_BANK_ITEM` (which takes its direction from the source).
/// The character cvars (upstream's `CVar::Character::Register`), `(name, default)`: kept in the
/// character's account-data section 1, not in the config file (`app/charcvars.rs`).
pub const CHAR_CVARS: &[(&str, &str)] = &[
    ("bagSlotFlags1", "0"),
    ("bagSlotFlags2", "0"),
    ("bagSlotFlags3", "0"),
    ("bagSlotFlags4", "0"),
    ("bankBagSlotFlags1", "0"),
    ("bankBagSlotFlags2", "0"),
    ("bankBagSlotFlags3", "0"),
    ("bankBagSlotFlags4", "0"),
    ("bankBagSlotFlags5", "0"),
    ("bankBagSlotFlags6", "0"),
];
/// Set when a VM installs this module: its registration pass, which applies the saved values.
pub static CHAR_CVARS_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub static BANK_STORES: Mutex<Vec<(i64, u32)>> = Mutex::new(Vec::new());

/// `ItemClass.dbc`'s names by class, and `ItemSubClass.dbc`'s (verbose first) by (class,
/// subclass), seated once by the mod's `app/mod.rs`.
static CLASS_NAMES: OnceLock<HashMap<u32, String>> = OnceLock::new();
static SUBCLASS_NAMES: OnceLock<HashMap<(u32, u32), String>> = OnceLock::new();

pub fn set_class_names(classes: HashMap<u32, String>, subclasses: HashMap<(u32, u32), String>) {
    let _ = CLASS_NAMES.set(classes);
    let _ = SUBCLASS_NAMES.set(subclasses);
}

/// A class's and a subclass's names.
pub(super) fn type_names(class: u32, sub: u32) -> (Option<&'static str>, Option<&'static str>) {
    (
        CLASS_NAMES.get().and_then(|m| m.get(&class)).map(String::as_str),
        SUBCLASS_NAMES.get().and_then(|m| m.get(&(class, sub))).map(String::as_str),
    )
}

/// `ITEMSUBCLASS_FLAG_USES_INVTYPE`: the armor materials, shown by slot rather than subclass.
const USES_INVTYPE: u32 = 0x200;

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
pub(super) fn bag_family_mask(raw: u32, class: u32, subclass: u32) -> u32 {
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

/// A Lua number argument, as `lua_isnumber` takes it (a numeric string too), truncated.
fn num(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(i) => Some(*i),
        Value::Number(n) => Some(*n as i64),
        Value::String(s) => s.to_string_lossy().trim().parse::<f64>().ok().map(|n| n as i64),
        _ => None,
    }
}

/// `SpellItemEnchantment.dbc`'s named rows: `(name, [(Effect, EffectPointsMin, EffectArg); 3])`.
static ENCHANTS: std::sync::OnceLock<std::collections::HashMap<u32, (String, [(u32, i32, u32); 3])>> =
    std::sync::OnceLock::new();

/// Seat the enchant table (the mod's `app/mod.rs`); a second call is ignored.
pub fn set_enchants(rows: std::collections::HashMap<u32, (String, [(u32, i32, u32); 3])>) {
    let _ = ENCHANTS.set(rows);
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    // C_Item.GetEnchantInfo(enchantID) (item/EnchantInfo.cpp): the named row as
    // { enchantID, name, effects = { {type, amount, arg}... }, spellID }, the spell the first
    // proc/equip/use effect names; nil for an unnamed or unknown id.
    {
        let c_item: mlua::Table = match lua.globals().get::<Value>("C_Item")? {
            Value::Table(t) => t,
            _ => {
                let t = lua.create_table()?;
                lua.globals().set("C_Item", t.clone())?;
                t
            }
        };
        c_item.set(
            "GetEnchantInfo",
            lua.create_function(|lua, id: Value| {
                let id = match id {
                    Value::Integer(i) => i as f64,
                    Value::Number(n) => n,
                    Value::String(s) => match s.to_string_lossy().trim().parse::<f64>() {
                        Ok(n) => n,
                        Err(_) => return Ok(Value::Nil),
                    },
                    _ => return Ok(Value::Nil),
                } as i64;
                if id <= 0 {
                    return Ok(Value::Nil);
                }
                let Some((name, effects)) = ENCHANTS.get().and_then(|m| m.get(&(id as u32))) else {
                    return Ok(Value::Nil);
                };
                let t = lua.create_table()?;
                t.set("enchantID", id)?;
                t.set("name", name.as_str())?;
                let list = lua.create_table()?;
                let mut spell = 0u32;
                let mut n = 0;
                for &(kind, amount, arg) in effects {
                    if kind == 0 {
                        continue;
                    }
                    if spell == 0 && matches!(kind, 1 | 3 | 7) && arg != 0 {
                        spell = arg;
                    }
                    n += 1;
                    let e = lua.create_table()?;
                    e.set("type", kind)?;
                    e.set("amount", amount)?;
                    e.set("arg", arg)?;
                    list.raw_set(n, e)?;
                }
                t.set("effects", list)?;
                if spell != 0 {
                    t.set("spellID", spell)?;
                }
                Ok(Value::Table(t))
            })?,
        )?;
    }
    CHAR_CVARS_LOADED.store(true, std::sync::atomic::Ordering::Relaxed);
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
                    super::loads::WANT.lock().unwrap().push((super::loads::Kind::Item, id, false));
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
            r.set("flags", t.flags)?;
            r.set("icon", t.icon.clone())?;
            // `FindOnUseSpellIDInRecord`: the first "Use:" spell.
            let on_use = t.spell_lines.iter().find(|l| l.trigger == TRIGGER_ON_USE && l.spell_id > 0);
            r.set("useSpell", on_use.map(|l| l.spell_id))?;
            let on_equip = t.spell_lines.iter().find(|l| l.trigger == TRIGGER_ON_EQUIP && l.spell_id > 0);
            r.set("equipSpell", on_equip.map(|l| l.spell_id))?;
            r.set("lockID", t.lock_id)?;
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
    // __classicapi_bag_durability(bag, slot) -> current, maximum: nothing for an empty slot or an
    // item without durability (`Item::Durability::PushDurabilityForItem`).
    lua.globals().set(
        "__classicapi_bag_durability",
        lua.create_function(|lua, (bag, slot): (i64, u32)| {
            let d = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::held::bag_slot(lua, &model, bag, slot).and_then(|s| s.durability)
            };
            Ok(match d {
                Some((cur, max)) if max > 0 => mlua::MultiValue::from_vec(vec![
                    Value::Integer(i64::from(cur)),
                    Value::Integer(i64::from(max)),
                ]),
                _ => mlua::MultiValue::new(),
            })
        })?,
    )?;
    // __classicapi_bag_repair_cost(bag, slot): the item's repair cost in copper, after the open
    // vendor's discount (the engine's `0x4faf30`); 0 for nothing to repair.
    lua.globals().set(
        "__classicapi_bag_repair_cost",
        lua.create_function(|lua, (bag, slot): (i64, u32)| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(crate::script::merchant::repair_cost_at(lua, &model, bag, slot))
        })?,
    )?;
    // Item GUIDs as upstream's `Guid::FormatAsString` writes them and `Guid::Parse` reads them.
    fn guid_string(guid: u64) -> Option<String> {
        (guid != 0).then(|| format!("0x{:08X}{:08X}", guid >> 32, guid as u32))
    }
    fn parse_guid(s: &mlua::String) -> Option<u64> {
        let s = s.to_string_lossy();
        let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
        if !(hex.len() == 8 || hex.len() == 16) || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u64::from_str_radix(hex, 16).ok()
    }
    // __classicapi_equip_guid(invSlot) / __classicapi_bag_guid(bag, slot): the item object's GUID
    // string at a slot, nil for an empty one (bank slots only while a banker is open).
    lua.globals().set(
        "__classicapi_equip_guid",
        lua.create_function(|lua, slot: i64| {
            let Ok(slot) = usize::try_from(slot) else { return Ok(None) };
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(crate::script::char_stats::own_inv_view(lua, &model, slot).and_then(|v| guid_string(v.guid)))
        })?,
    )?;
    lua.globals().set(
        "__classicapi_bag_guid",
        lua.create_function(|lua, (bag, slot): (i64, u32)| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(crate::script::held::bag_slot(lua, &model, bag, slot).and_then(|s| guid_string(s.guid)))
        })?,
    )?;
    // __classicapi_stack_count(guid, sold) -> the item object's `ITEM_FIELD_STACK_COUNT`; with
    // `sold`, only of an item in the buyback.
    lua.globals().set(
        "__classicapi_stack_count",
        lua.create_function(|lua, (guid, sold): (mlua::String, bool)| {
            let Some(guid) = parse_guid(&guid) else { return Ok(0) };
            Ok(crate::script::live::ask(lua, &StackCountNow { guid, sold }).unwrap_or(0))
        })?,
    )?;
    // __classicapi_bag_charges(bag, slot) -> charges, count | nil: `ITEM_FIELD_SPELL_CHARGES[0]`
    // as stored (negative when the item is used up as they run out) and the stack size.
    lua.globals().set(
        "__classicapi_bag_charges",
        lua.create_function(|lua, (bag, slot): (i64, u32)| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(match crate::script::held::bag_slot(lua, &model, bag, slot).filter(|s| s.item_id != 0) {
                Some(s) => (Some(s.spell_charges[0]), Some(s.count.max(1))),
                None => (None, None),
            })
        })?,
    )?;
    // __classicapi_guid_ok(s) -> whether s parses as an item GUID (`Guid::Parse`), nonzero.
    lua.globals().set(
        "__classicapi_guid_ok",
        lua.create_function(|_, s: Value| {
            Ok(matches!(s, Value::String(ref s) if parse_guid(s).is_some_and(|g| g != 0)))
        })?,
    )?;
    // __classicapi_is_locked(guid) / __classicapi_set_lock(guid, locked): the client's own item
    // lock (`item+0x314` bit 0), setting it as `LockItem`/`UnlockItem` do, ITEM_LOCK_CHANGED included.
    lua.globals().set(
        "__classicapi_is_locked",
        lua.create_function(|lua, s: mlua::String| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(parse_guid(&s).is_some_and(|g| crate::script::cursor::item_locked(&model, g)))
        })?,
    )?;
    lua.globals().set(
        "__classicapi_set_lock",
        lua.create_function(|lua, (s, locked): (mlua::String, bool)| {
            let Some(guid) = parse_guid(&s).filter(|&g| g != 0) else { return Ok(()) };
            crate::script::tick::verb(lua, |model| {
                if locked {
                    crate::script::cursor::lock_item(model, guid)
                } else {
                    crate::script::cursor::unlock_item(model, guid)
                }
            });
            Ok(())
        })?,
    )?;
    // __classicapi_unlock_all(): the engine's unlock-all sweep, one ITEM_LOCK_CHANGED at its end.
    lua.globals().set(
        "__classicapi_unlock_all",
        lua.create_function(|lua, ()| {
            crate::script::tick::verb(lua, |model| {
                let guids: Vec<u64> = model.item_locks.iter().copied().collect();
                for guid in guids {
                    model.set_item_lock(guid, false);
                }
                crate::script::cursor::raise_lock_changed(model);
            });
            Ok(())
        })?,
    )?;
    // GetItemClassInfo(classID) -> className, nil for an unknown class (item/TypeInfo.cpp).
    let class_info = lua.create_function(|_, class: Value| {
        let Some(class) = num(&class) else {
            return Err(mlua::Error::RuntimeError("Usage: GetItemClassInfo(classID)".into()));
        };
        Ok(CLASS_NAMES
            .get()
            .and_then(|m| m.get(&(class as u32)))
            .filter(|n| !n.is_empty())
            .cloned())
    })?;
    // GetItemSubClassInfo(classID, subClassID) -> subClassName, subClassUsesInvType; nil for a
    // pair with no row.
    let subclass_info = lua.create_function(|lua, (class, sub): (Value, Value)| {
        let (Some(class), Some(sub)) = (num(&class), num(&sub)) else {
            return Err(mlua::Error::RuntimeError(
                "Usage: C_Item.GetItemSubClassInfo(classID, subClassID)".into(),
            ));
        };
        let key = (class as u32, sub as u32);
        let Some(name) = SUBCLASS_NAMES.get().and_then(|m| m.get(&key)) else {
            return Ok(mlua::MultiValue::from_vec(vec![Value::Nil]));
        };
        let flags = SUBCLASS_FLAGS.get().and_then(|m| m.get(&key)).copied().unwrap_or(0);
        Ok(mlua::MultiValue::from_vec(vec![
            Value::String(lua.create_string(name)?),
            Value::Boolean(flags & USES_INVTYPE != 0),
        ]))
    })?;
    lua.globals().set("GetItemClassInfo", class_info.clone())?;
    lua.globals().set("GetItemSubClassInfo", subclass_info.clone())?;
    lua.globals().set("__classicapi_item_class_info", class_info)?;
    lua.globals().set("__classicapi_item_subclass_info", subclass_info)?;
    // __classicapi_search_fold(text, locale): the bag search's case and accent folding.
    lua.globals().set(
        "__classicapi_search_fold",
        lua.create_function(|_, (text, locale): (mlua::String, Option<String>)| {
            Ok(fold(&text.to_string_lossy(), locale.as_deref().unwrap_or("")))
        })?,
    )?;
    Ok(())
}
