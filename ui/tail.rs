//! The last of ClassicAPI's plain functions: what they ask the app, and the pieces their Lua half
//! (`ui/lua/tail.lua`) reads.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI8, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

use mlua::{Lua, MultiValue, Value};

use crate::script::live::{ask, LiveQuery};
use crate::script::stdlib::{OCTO_CHAT_SENDER, OCTO_CHUNK_RESULT, OCTO_STANDING};
use crate::script::tradeskill::{octo_refilter, OCTO_TRADE_FILTER};
use crate::script::Model;
use crate::script::{TradeSkillDifficulty, TradeSkillRecipe};

/// One field of an item's record, by its `C_Item.GetItemData` key.
pub enum Field {
    Num(f64),
    Text(String),
    List(Vec<f64>),
    /// `[key] = value`.
    Map(Vec<(u32, f64)>),
    Rows(Vec<Vec<(&'static str, f64)>>),
}

/// The cached record of an item (`item/GetData.cpp`), `None` for one not held.
pub struct ItemDataNow(pub u32);
impl LiveQuery for ItemDataNow {
    type Answer = Option<Vec<(&'static str, Field)>>;
}

/// Whether a spell goes past every one of an arm's auras (the caster validator's scan).
pub struct ArmExemptNow(pub u32, pub Vec<u32>);
impl LiveQuery for ArmExemptNow {
    type Answer = bool;
}

/// `Spell::Range::CastVsUnit`: the spell, the unit, and whether the pet casts it. `None` where the
/// range says nothing of the unit.
pub struct CastRangeNow {
    pub spell: u32,
    pub unit: u64,
    pub pet: bool,
}
impl LiveQuery for CastRangeNow {
    type Answer = Option<bool>;
}

/// `Spell::Cooldown::ReportsGlobalCooldown` of a spell in the player's or the pet's list, with the
/// cooldown it has now: `(start seconds, duration seconds, enabled, on the global cooldown)`.
pub struct SpellCooldownNow {
    pub spell: u32,
    pub pet: bool,
}
impl LiveQuery for SpellCooldownNow {
    type Answer = bool;
}

/// The gossip point of interest: name, icon, x, y, map, flags.
pub struct PoiNow;
impl LiveQuery for PoiNow {
    type Answer = Option<(String, u32, f32, f32, u32, u32)>;
}

/// The spells the player's class and race get at a level, 0 for the player's own.
pub struct LevelSpellsNow(pub u32);
impl LiveQuery for LevelSpellsNow {
    type Answer = Vec<u32>;
}

/// Whether the player is channeling at a game object someone else made.
pub struct RitualNow;
impl LiveQuery for RitualNow {
    type Answer = bool;
}

/// A game object's cached template: name, type, display ID.
pub struct ObjectRecordNow(pub u32);
impl LiveQuery for ObjectRecordNow {
    type Answer = Option<(String, u32, u32)>;
}

/// How the world cursor would read an object: its interact mode's image, whether it is one, whether
/// it can be used from here, and whether it is only the pointer.
pub struct CursorOver(pub u64);
#[derive(Clone, Default)]
pub struct CursorMark {
    pub stem: String,
    pub interact: bool,
    pub now: bool,
    pub pointer: bool,
    pub object: bool,
}
impl LiveQuery for CursorOver {
    type Answer = CursorMark;
}

/// The binding names of the keys held down.
pub static HELD: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// `C_AutoLoot.SetUseAutoLootToggle`: -1 leaves `autoLootDefault` its say.
pub static AUTO_LOOT: AtomicI8 = AtomicI8::new(-1);
/// `C_NamePlate.SetNamePlateSize`: two `f32` bits, 0 for the engine's own size.
pub static PLATE_SIZE: AtomicU64 = AtomicU64::new(0);
/// A cvar's temporary value and the one it stands over, by lowercased name.
pub static TEMP_CVARS: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);

/// The trade skill window's own filters (`tradeskill/Filter.cpp`). `text` holds, per recipe spell,
/// whether the name and level filters pass it; one not looked at yet passes.
#[derive(Default)]
struct TradeFilter {
    line: u32,
    makeable: bool,
    skill_ups: bool,
    text: HashMap<u32, bool>,
    unread: bool,
}
static TRADE: Mutex<Option<TradeFilter>> = Mutex::new(None);

fn trade_passes(line: u32, r: &TradeSkillRecipe) -> bool {
    let Ok(mut held) = TRADE.lock() else { return true };
    let Some(f) = held.as_mut() else { return true };
    if f.line != line {
        return !(f.skill_ups && r.difficulty == TradeSkillDifficulty::Trivial);
    }
    if (f.makeable && r.num_available == 0 && !r.reagents.is_empty())
        || (f.skill_ups && r.difficulty == TradeSkillDifficulty::Trivial)
    {
        return false;
    }
    if f.text.is_empty() {
        return true;
    }
    let passes = f.text.get(&r.spell_id).copied();
    f.unread |= passes.is_none();
    passes.unwrap_or(true)
}

/// `folder.path.file`, lowercased, of an addon file's chunk name.
fn module_of(source: &str) -> Option<String> {
    const PREFIX: &str = "@interface\\addons\\";
    let path = source.to_ascii_lowercase().replace('/', "\\");
    let path = path.strip_prefix(PREFIX)?.strip_suffix(".lua")?.replace('\\', ".");
    path.contains('.').then_some(path)
}

const REG_MODULES: &str = "ClassicAPI_Modules";

fn keep_module(lua: &Lua, source: &str, value: Value) {
    let Some(module) = module_of(source) else { return };
    if let Ok(modules) = lua.named_registry_value::<mlua::Table>(REG_MODULES) {
        let _ = modules.raw_set(module, value);
    }
}

const EFFECT_DISENCHANT: u32 = 99;

fn guid_of(lua: &Lua, token: &Value) -> Option<u64> {
    let Value::String(s) = token else { return None };
    let model = lua.app_data_ref::<Model>()?;
    crate::script::unit::guid_of(lua, &model, &s.to_string_lossy()).ok().flatten().filter(|&g| g != 0)
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_spell_school(spell) -> the school's bit; nil for an unknown spell.
    g.set(
        "__classicapi_spell_school",
        lua.create_function(|_, id: u32| Ok(super::spell::row(id).map(|r| r.school_mask)))?,
    )?;
    // __classicapi_exempt(spell, aura, ...): whether the spell goes past every such aura on me.
    g.set(
        "__classicapi_exempt",
        lua.create_function(|lua, (id, auras): (u32, mlua::Variadic<u32>)| {
            Ok(ask(lua, &ArmExemptNow(id, auras.to_vec())).unwrap_or(false))
        })?,
    )?;
    // __classicapi_book_spell(slot) -> the spell of a slot of the player's book.
    g.set(
        "__classicapi_book_spell",
        lua.create_function(|lua, slot: usize| {
            let Some(model) = lua.app_data_ref::<Model>() else { return Ok(None) };
            Ok(crate::script::spellbook::player_ids(lua, &model).get(slot.wrapping_sub(1)).copied())
        })?,
    )?;
    // __classicapi_cast_range(spell, unit, pet) -> true, false, or nil where range says nothing.
    g.set(
        "__classicapi_cast_range",
        lua.create_function(|lua, (spell, unit, pet): (u32, Value, bool)| {
            let Some(unit) = guid_of(lua, &unit) else { return Ok(None) };
            Ok(ask(lua, &CastRangeNow { spell, unit, pet }).flatten())
        })?,
    )?;
    // __classicapi_spell_cooldown(spell, pet) -> start, duration, enabled, on the global cooldown.
    g.set(
        "__classicapi_spell_cooldown",
        lua.create_function(|lua, (spell, pet): (u32, bool)| {
            use crate::script::CooldownQuery as Q;
            let query = if pet { Q::PetSpell(spell) } else { Q::Spell(spell) };
            let now = crate::script::clock::now(lua);
            Ok(match crate::script::cooldown_read::read_live(lua, query).flatten() {
                Some((start, duration, enabled)) => {
                    let gcd = ask(lua, &SpellCooldownNow { spell, pet }).unwrap_or(false);
                    (crate::script::clock::held_start(start, enabled, now), duration, enabled, gcd)
                }
                None => (0.0, 0.0, true, false),
            })
        })?,
    )?;
    // __classicapi_item_data(itemID) -> every static field of a cached item.
    g.set(
        "__classicapi_item_data",
        lua.create_function(|lua, id: u32| {
            let Some(fields) = ask(lua, &ItemDataNow(id)).flatten() else { return Ok(None) };
            let t = lua.create_table()?;
            for (key, field) in fields {
                match field {
                    Field::Num(n) => t.set(key, n)?,
                    Field::Text(s) => t.set(key, s)?,
                    Field::List(l) => t.set(key, lua.create_sequence_from(l)?)?,
                    Field::Map(m) => {
                        let row = lua.create_table()?;
                        for (k, v) in m {
                            row.raw_set(k, v)?;
                        }
                        t.set(key, row)?;
                    }
                    Field::Rows(rows) => {
                        let list = lua.create_table()?;
                        for (i, r) in rows.into_iter().enumerate() {
                            let row = lua.create_table()?;
                            for (k, v) in r {
                                row.set(k, v)?;
                            }
                            list.raw_set(i + 1, row)?;
                        }
                        t.set(key, list)?;
                    }
                }
            }
            let kind = |k: &str| t.get::<Option<u32>>(k).map(Option::unwrap_or_default);
            let (class, sub, inv, family) =
                (kind("classID")?, kind("subclassID")?, kind("inventoryType")?, kind("bagFamily")?);
            let (class_name, sub_name) = super::items::type_names(class, sub);
            t.set("className", class_name)?;
            t.set("subclassName", sub_name)?;
            t.set("equipLoc", crate::script::tooltip_item::octo_inv_type(inv).unwrap_or(""))?;
            t.set("bagFamily", super::items::bag_family_mask(family, class, sub))?;
            Ok(Some(t))
        })?,
    )?;
    // __classicapi_poi() -> name, icon, x, y, map, flags.
    g.set(
        "__classicapi_poi",
        lua.create_function(|lua, ()| {
            let Some((name, icon, x, y, map, flags)) = ask(lua, &PoiNow).flatten() else {
                return Ok(MultiValue::new());
            };
            Ok(MultiValue::from_vec(vec![
                Value::String(lua.create_string(name)?),
                Value::Integer(icon.into()),
                Value::Number(x.into()),
                Value::Number(y.into()),
                Value::Integer(map.into()),
                Value::Integer(flags.into()),
            ]))
        })?,
    )?;
    g.set(
        "__classicapi_level_spells",
        lua.create_function(|lua, level: u32| {
            lua.create_sequence_from(ask(lua, &LevelSpellsNow(level)).unwrap_or_default())
        })?,
    )?;
    g.set(
        "__classicapi_knows_disenchant",
        lua.create_function(|lua, ()| {
            let known = super::spell::known_spells(lua);
            Ok(known.into_iter().filter_map(super::spell::row).any(|r| r.effects.contains(&EFFECT_DISENCHANT)))
        })?,
    )?;
    g.set("IsAssistingRitual", lua.create_function(|lua, ()| Ok(ask(lua, &RitualNow).unwrap_or(false)))?)?;
    g.set(
        "__classicapi_object_record",
        lua.create_function(|lua, id: u32| {
            Ok(match ask(lua, &ObjectRecordNow(id)).flatten() {
                Some((name, kind, display)) => (Some(name), Some(kind), Some(display)),
                None => (None, None, None),
            })
        })?,
    )?;
    // __classicapi_unit_on_quest(unit, questID)
    g.set(
        "__classicapi_unit_on_quest",
        lua.create_function(|lua, (unit, quest): (String, u32)| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            if crate::script::unit::guid_of(lua, &model, &unit).ok().flatten().is_none() {
                return Ok(false);
            }
            let v = crate::script::unit::view(lua, &model, &unit);
            Ok(quest != 0 && v.is_some_and(|v| v.has_object && v.quest_log.iter().any(|s| s[0] == quest)))
        })?,
    )?;
    // __classicapi_pet_slot(index) -> the 1-based slot's name, texture, isToken, active, autocast
    // allowed and on, spell.
    g.set(
        "__classicapi_pet_slot",
        lua.create_function(|lua, index: u32| {
            let Some(v) = crate::script::pet::slot_now(lua, index).filter(|v| v.packed != 0) else {
                return Ok(MultiValue::new());
            };
            let text = |s: &Option<String>| match s {
                Some(s) => Ok(Value::String(lua.create_string(s)?)),
                None => Ok::<_, mlua::Error>(Value::Nil),
            };
            Ok(MultiValue::from_vec(vec![
                text(&v.name)?,
                text(&v.texture)?,
                Value::Boolean(v.is_token),
                Value::Boolean(v.active),
                Value::Boolean(v.autocast_allowed),
                Value::Boolean(v.autocast_enabled),
                v.spell_id.map_or(Value::Nil, |s| Value::Integer(s.into())),
            ]))
        })?,
    )?;
    // __classicapi_pet_usable(spell): the pet bar's usability of the pet's spell.
    g.set(
        "__classicapi_pet_usable",
        lua.create_function(|lua, spell: u32| {
            let q = super::spellchecks::SpellUsableNow { spell, pet_book: true, in_pet_book: true };
            Ok(ask(lua, &q).unwrap_or((false, false)).0)
        })?,
    )?;
    // __classicapi_cursor_over(unit) -> image, is an interact, in reach, only the pointer, object.
    g.set(
        "__classicapi_cursor_over",
        lua.create_function(|lua, unit: Value| {
            let mark = guid_of(lua, &unit).and_then(|g| ask(lua, &CursorOver(g)));
            Ok(mark.map_or((None, false, false, false, false), |m| {
                (Some(m.stem), m.interact, m.now, m.pointer, m.object)
            }))
        })?,
    )?;
    g.set(
        "__classicapi_key_held",
        lua.create_function(|_, name: String| {
            Ok(HELD.lock().is_ok_and(|h| h.as_ref().is_some_and(|h| h.contains(&name))))
        })?,
    )?;
    g.set(
        "__classicapi_mouse_held",
        lua.create_function(|_, ()| Ok(super::player::MOUSE.load(Relaxed)))?,
    )?;
    // The switch does not outlive the interface.
    AUTO_LOOT.store(-1, Relaxed);
    g.set(
        "__classicapi_auto_loot",
        lua.create_function(|_, on: bool| {
            AUTO_LOOT.store(on.into(), Relaxed);
            Ok(())
        })?,
    )?;
    // __classicapi_plate_size([width, height]) -> the size set, nothing for the engine's own.
    g.set(
        "__classicapi_plate_size",
        lua.create_function(|_, (w, h): (Option<f32>, Option<f32>)| {
            if let (Some(w), Some(h)) = (w, h) {
                PLATE_SIZE.store(u64::from(w.to_bits()) << 32 | u64::from(h.to_bits()), Relaxed);
            }
            let held = PLATE_SIZE.load(Relaxed);
            Ok(if held == 0 {
                (None, None)
            } else {
                (Some(f32::from_bits((held >> 32) as u32)), Some(f32::from_bits(held as u32)))
            })
        })?,
    )?;
    // __classicapi_temp_cvar(name[, temp, saved]): keep or drop a temporary value.
    g.set(
        "__classicapi_temp_cvar",
        lua.create_function(|_, (name, temp, saved): (String, Option<String>, Option<String>)| {
            if let Ok(mut held) = TEMP_CVARS.lock() {
                let held = held.get_or_insert_default();
                match (temp, saved) {
                    (Some(t), Some(s)) => held.insert(name.to_ascii_lowercase(), (t, s)),
                    _ => held.remove(&name.to_ascii_lowercase()),
                };
            }
            Ok(())
        })?,
    )?;
    // __classicapi_held_temp(name) -> temp, saved.
    g.set(
        "__classicapi_held_temp",
        lua.create_function(|_, name: String| {
            let held = TEMP_CVARS.lock().ok().and_then(|h| h.as_ref()?.get(&name.to_ascii_lowercase()).cloned());
            Ok(held.map_or((None, None), |(t, s)| (Some(t), Some(s))))
        })?,
    )?;
    g.set(
        "__classicapi_chat_sender",
        lua.create_function(|_, ()| {
            let guid = OCTO_CHAT_SENDER.load(Relaxed);
            Ok((guid != 0).then(|| format!("0x{guid:016X}")))
        })?,
    )?;
    g.set(
        "__classicapi_standing_now",
        lua.create_function(|_, ()| {
            let now = OCTO_STANDING.lock().ok().and_then(|n| *n);
            Ok(now.map_or((None, None, None), |(f, s, d)| (Some(f), Some(s), Some(d))))
        })?,
    )?;
    // __classicapi_item_slot(itemID) -> inventory type, item level; nil for one not held.
    g.set(
        "__classicapi_item_slot",
        lua.create_function(|lua, id: u32| {
            let Some(fields) = ask(lua, &ItemDataNow(id)).flatten() else { return Ok((None, None)) };
            let num = |key: &str| {
                fields.iter().find(|(k, _)| *k == key).and_then(|(_, f)| match f {
                    Field::Num(n) => Some(*n),
                    _ => None,
                })
            };
            Ok((num("inventoryType"), num("itemLevel")))
        })?,
    )?;
    // The trade skill filters.
    if let Ok(mut f) = OCTO_TRADE_FILTER.write() {
        *f = Some(trade_passes);
    }
    if let Ok(mut f) = TRADE.lock() {
        *f = None;
    }
    // __classicapi_trade_filter(line, makeable, skillUps, { [spell] = passes })
    g.set(
        "__classicapi_trade_filter",
        lua.create_function(|lua, (line, makeable, skill_ups, text): (u32, bool, bool, Option<HashMap<u32, bool>>)| {
            if let Ok(mut f) = TRADE.lock() {
                *f = Some(TradeFilter { line, makeable, skill_ups, text: text.unwrap_or_default(), unread: false });
            }
            octo_refilter(&mut lua.app_data_mut::<Model>().expect("model app_data"));
            Ok(())
        })?,
    )?;
    // Whether a recipe came since the filters last looked at them all.
    g.set(
        "__classicapi_trade_unread",
        lua.create_function(|_, ()| Ok(TRADE.lock().is_ok_and(|f| f.as_ref().is_some_and(|f| f.unread))))?,
    )?;
    // __classicapi_trade_recipes() -> the open line, { { spell, product, name, words... }, ... }
    g.set(
        "__classicapi_trade_recipes",
        lua.create_function(|lua, ()| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let Some(t) = model.trade_skill.as_ref() else { return Ok((0, None)) };
            let list = lua.create_table()?;
            for (i, r) in t.recipes.iter().enumerate() {
                let row = lua.create_table()?;
                row.raw_set(1, r.spell_id)?;
                row.raw_set(2, r.product_item)?;
                row.raw_set(3, r.name.as_str())?;
                let words = r.reagents.iter().filter_map(|g| g.name.as_deref());
                for (k, w) in words.chain(r.tools.iter().map(|t| t.0.as_str())).enumerate() {
                    row.raw_set(4 + k, w)?;
                }
                list.raw_set(i + 1, row)?;
            }
            Ok((t.line, Some(list)))
        })?,
    )?;
    // import(name): what an addon file returned (`script/Import.cpp`).
    lua.set_named_registry_value(REG_MODULES, lua.create_table()?)?;
    if let Ok(mut keep) = OCTO_CHUNK_RESULT.write() {
        *keep = Some(keep_module);
    }
    g.set(
        "import",
        lua.create_function(|lua, name: String| {
            let mut full = String::new();
            if name.starts_with('.') {
                let source = lua.inspect_stack(1, |d| d.source().source.map(|s| s.to_string())).flatten();
                let module = source.as_deref().and_then(module_of);
                let Some((folder, _)) = module.as_deref().and_then(|m| m.rsplit_once('.')) else {
                    return Err(mlua::Error::runtime(format!(
                        "import: '{name}' is relative, but the caller is not an addon file"
                    )));
                };
                full.push_str(folder);
            }
            full.push_str(&name.to_ascii_lowercase());
            match lua.named_registry_value::<mlua::Table>(REG_MODULES)?.raw_get::<Value>(full)? {
                Value::Nil => Err(mlua::Error::runtime(format!("import: no module '{name}'"))),
                v => Ok(v),
            }
        })?,
    )?;
    Ok(())
}
