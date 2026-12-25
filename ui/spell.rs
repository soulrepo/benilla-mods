//! `GetSpellInfo` and the `C_Spell` readers over the client's Spell.dbc, as ClassicAPI's
//! `spell/Info.cpp`: an id reads any spell, a name only one the books know (a bare name the
//! highest rank). The cost, cast time, range and shown icon are the caster's, from the app.

use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Value};

/// One `Spell.dbc` row as `GetSpellInfo` answers it.
pub struct SpellRow {
    pub name: String,
    pub rank: String,
    pub icon: Option<String>,
    /// `activeIconID`'s icon, `None` without one.
    pub active_icon: Option<String>,
    /// The base cast time in ms (no haste or level scaling); `None` without a cast-time row.
    pub cast_ms: Option<i32>,
    pub range: Option<(f32, f32)>,
    /// `Reagent[8]`/`ReagentCount[8]`: the consumed items and counts, empty slots left out.
    pub reagents: Vec<(u32, u32)>,
    /// `Attributes`: 0x4 / 0x400 lands on the next swing, 0x40 passive.
    pub attributes: u32,
    /// `SchoolMask` as a bit (1 physical, 2 holy, ...).
    pub school_mask: u32,
    /// `PowerType` and `ManaCost` / `ManaCostPct` (percent of base mana).
    pub power: (u32, u32, u32),
    /// Applies `SPELL_AURA_MOUNTED` (78): a mount.
    pub mount: bool,
    /// `Effect[3]`.
    pub effects: [u32; 3],
    /// `EffectImplicitTargetA[3]` / `EffectImplicitTargetB[3]`.
    pub targets_a: [u32; 3],
    pub targets_b: [u32; 3],
    /// `SpellLevel`, `BaseLevel`, `MaxLevel`.
    pub levels: (u32, u32, u32),
    /// The largest `SpellRadius.dbc` radius of the three effects; `None` with no radius.
    pub base_radius: Option<f32>,
    /// Each effect's `(EffectApplyAuraName, EffectMiscValue, EffectBasePoints + EffectBaseDice)`:
    /// the fixed-die value `GetItemStats` folds an equip aura in at (`ui/stats.rs`).
    pub auras: [(u32, i32, i32); 3],
    /// `EquippedItemClass` (-1 none), `EquippedItemSubClassMask`, `EquippedItemInventoryTypeMask`.
    pub equipped: (i32, u32, u32),
    /// `EffectMechanic[3]`: each effect's `SpellMechanic.dbc` id, 0 for none.
    pub effect_mechanics: [u32; 3],
    /// `PreventionType`: 1 silence, 2 pacify.
    pub prevention_type: u32,
    /// `EffectTriggerSpell[3]`.
    pub trigger_spells: [u32; 3],
    /// `SpellFamilyName` and `SpellFamilyFlags`.
    pub family: (u32, u64),
    /// Each effect's columns as stored, for `C_Spell.GetSpellEffectInfo`.
    pub effect_info: [EffectInfo; 3],
    /// `Mechanic`: the spell's own, which an effect with none takes.
    pub mechanic: u32,
    /// `AttributesEx2`: 0x20 auto-repeats.
    pub attributes_ex2: u32,
    /// `EffectItemType[3]`: the item a create-item effect makes.
    pub created: [u32; 3],
    /// `InterruptFlags`: 0x8 a swing restarts after it.
    pub interrupt_flags: u32,
    /// `Dispel`: 1 magic, 2 curse, 3 disease, 4 poison.
    pub dispel: u32,
}

/// One effect of a `Spell.dbc` row, unmodified (`spell/EffectInfo.cpp`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EffectInfo {
    pub effect: u32,
    pub aura: u32,
    pub base_points: i32,
    pub base_dice: i32,
    pub die_sides: i32,
    pub points_per_level: f32,
    pub dice_per_level: f32,
    pub misc_value: i32,
}

/// The player's known spells, the client's known-spell bitmap (`Spell::Known::ForEach`), ascending.
pub struct KnownSpellsNow;

impl crate::script::live::LiveQuery for KnownSpellsNow {
    type Answer = Vec<u32>;
}

/// [`KnownSpellsNow`], or the VM's own copy with no host to ask.
pub(super) fn known_spells(lua: &Lua) -> Vec<u32> {
    crate::script::live::ask(lua, &KnownSpellsNow).unwrap_or_else(|| {
        let mut ids: Vec<u32> = lua
            .app_data_ref::<crate::script::Model>()
            .map(|m| m.known_spells.iter().copied().collect())
            .unwrap_or_default();
        ids.sort_unstable();
        ids
    })
}

/// The reactive spells the engine's list last called usable (`app/overlay.rs`).
pub static REACTIVE_USABLE: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

/// `Spell::Interruptible`'s spell facts: the schools of the interrupt and silence effects a
/// spell carries (one `TRIGGER_SPELL` hop followed, the triggered spell's school counting).
fn stops(row: &SpellRow, follow: bool, out: &mut (u32, u32)) {
    const INTERRUPT_CAST: u32 = 68;
    const APPLY_AURA: u32 = 6;
    const TRIGGER_SPELL: u32 = 64;
    const MOD_SILENCE: u32 = 27;
    for i in 0..3 {
        match row.effects[i] {
            INTERRUPT_CAST => out.0 |= row.school_mask,
            APPLY_AURA if row.auras[i].0 == MOD_SILENCE => out.1 |= row.school_mask,
            TRIGGER_SPELL if follow && row.trigger_spells[i] != 0 => {
                if let Some(t) = self::row(row.trigger_spells[i]) {
                    stops(t, false, out);
                }
            }
            _ => {}
        }
    }
}

/// `__classicapi_spell_stops(id) -> interruptSchools, silenceSchools`.
fn spell_stops(id: u32) -> (u32, u32) {
    let mut out = (0, 0);
    if let Some(r) = row(id) {
        stops(r, true, &mut out);
    }
    out
}

/// `__classicapi_cast_strip(id, interrupt, silence) -> interrupt, silence`: the schools left
/// once an aura `id` the caster has strips what it makes the caster immune to.
fn cast_strip(id: u32, mut cap: (u32, u32)) -> (u32, u32) {
    const INTERRUPT_CAST: i32 = 68;
    const MOD_SILENCE: i32 = 27;
    const MECHANIC_SILENCE: i32 = 9;
    const MECHANIC_INTERRUPT: i32 = 26;
    let Some(r) = row(id) else { return cap };
    for &(aura, misc, _) in &r.auras {
        match aura {
            // SPELL_AURA_EFFECT_IMMUNITY, STATE_IMMUNITY, SCHOOL_IMMUNITY, MECHANIC_IMMUNITY.
            37 if misc == INTERRUPT_CAST => cap.0 = 0,
            38 if misc == MOD_SILENCE => cap.1 = 0,
            39 => {
                cap.0 &= !(misc as u32);
                cap.1 &= !(misc as u32);
            }
            77 if misc == MECHANIC_INTERRUPT => cap.0 = 0,
            77 if misc == MECHANIC_SILENCE => cap.1 = 0,
            _ => {}
        }
    }
    cap
}

struct Table {
    rows: HashMap<u32, SpellRow>,
}

static SPELLS: OnceLock<Table> = OnceLock::new();

/// Seat the spell table (the mod's `app/mod.rs`); a second call is ignored.
pub fn set_spells(rows: HashMap<u32, SpellRow>) {
    let _ = SPELLS.set(Table { rows });
}

pub(super) fn row(id: u32) -> Option<&'static SpellRow> {
    SPELLS.get()?.rows.get(&id)
}

/// What `ReadSpellInfo` reads off the caster, the player or (`pet`) its pet: the effective cost
/// and per-second cost (`0x6e31b0`, `0x6e3300`), the cast time with negatives kept (`0x6e3340`),
/// the range with a null target, and the icon the spell shows (`DisplayIconPath`).
#[derive(Clone, Copy, Debug)]
pub struct SpellInfoNow {
    pub spell: u32,
    pub pet: bool,
}

/// [`SpellInfoNow`]'s answer. The costs are in the power's stored units, before the display
/// divisor.
#[derive(Clone, Debug, Default)]
pub struct SpellInfoLive {
    /// -1 with no caster, as the cost helper answers.
    pub cost: i32,
    pub per_second: i32,
    pub cast_ms: i32,
    pub range: (f32, f32),
    /// The weapon for Attack and an auto-repeat shot, the made item for a recipe with the
    /// placeholder icon, else the spell's own.
    pub shown_icon: Option<String>,
}

impl crate::script::live::LiveQuery for SpellInfoNow {
    type Answer = SpellInfoLive;
}

/// `ReadSpellInfo`'s values for `id`.
struct Info {
    row: &'static SpellRow,
    live: SpellInfoLive,
}

/// `Unit::Power::DisplayDivisor` (`0x6e7130`): rage in tenths, happiness in thousandths.
fn display_divisor(power_type: u32) -> i32 {
    match power_type {
        1 => 10,
        4 => 1000,
        _ => 1,
    }
}

fn read_info(lua: &Lua, id: u32, pet: bool) -> Option<Info> {
    let row = row(id)?;
    let live = crate::script::live::ask(lua, &SpellInfoNow { spell: id, pet }).unwrap_or_else(|| SpellInfoLive {
        cost: row.power.1 as i32,
        per_second: 0,
        cast_ms: row.cast_ms.unwrap_or(0),
        range: row.range.unwrap_or((0.0, 0.0)),
        shown_icon: row.icon.clone(),
    });
    Some(Info { row, live })
}

impl Info {
    /// `(cost, isFunnel)`: a positive per-second cost replaces the cost; a negative cost is 0.
    fn cost(&self) -> (i32, bool) {
        let div = display_divisor(self.row.power.0);
        let cost = self.live.cost / div;
        let per_second = self.live.per_second / div;
        if per_second > 0 {
            (per_second, true)
        } else {
            (cost.max(0), false)
        }
    }

    /// 0 for a passive.
    fn cast_ms(&self) -> i32 {
        if self.row.attributes & 0x40 != 0 {
            0
        } else {
            self.live.cast_ms
        }
    }
}

/// C's `atoi`: leading white space, a sign, then digits.
fn atoi(s: &[u8]) -> i64 {
    let mut i = 0;
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let neg = match s.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut n: i64 = 0;
    while let Some(d) = s.get(i).filter(|d| d.is_ascii_digit()) {
        n = (n * 10 + i64::from(d - b'0')).min(1 << 32);
        i += 1;
    }
    if neg {
        -n
    } else {
        n
    }
}

/// A spell id as an `int`: 0 for anything not in 1..=i32::MAX.
pub(super) fn as_id(n: i64) -> u32 {
    u32::try_from(n).ok().filter(|&n| n <= i32::MAX as u32).unwrap_or(0)
}

/// `Spell::Arg::NameToSpellID` (`0x4b3bc0`): the spell the books know by `name`, `Name(Rank N)`
/// or a bare name for the highest rank, with the book it is in; 0 for none.
pub(super) fn name_to_spell(lua: &Lua, name: &[u8]) -> (u32, bool) {
    if name.is_empty() {
        return (0, false);
    }
    let Some(model) = lua.app_data_ref::<crate::script::Model>() else {
        return (0, false);
    };
    match crate::script::spellbook::resolve_now(lua, &model, name) {
        Some(n) => (n.spell_id, n.pet),
        None => (0, false),
    }
}

/// `Spell::Arg::ResolveSpellID`, the `C_Spell` argument: a number is the id, a string holding
/// `spell:` the number after it, a string starting with a positive number that number, any other
/// string a name in the books.
pub(super) fn resolve_spell_id(lua: &Lua, v: &Value) -> u32 {
    if let Some(n) = crate::script::binding_abi::is_number(lua, v.clone()) {
        return if n.is_finite() { as_id(n as i64) } else { 0 };
    }
    let Value::String(s) = v else { return 0 };
    let b = s.as_bytes();
    if let Some(at) = b.windows(6).position(|w| w == b"spell:") {
        return as_id(atoi(&b[at + 6..]));
    }
    match atoi(&b) {
        n if n > 0 => as_id(n),
        _ => name_to_spell(lua, &b).0,
    }
}

/// The id after `Hspell:` in a link, 0 when `s` is no spell link.
fn spell_id_from_link(s: &[u8]) -> u32 {
    let Some(at) = s.windows(7).position(|w| w == b"Hspell:") else { return 0 };
    let digits = &s[at + 7..];
    if !digits.first().is_some_and(u8::is_ascii_digit) {
        return 0;
    }
    as_id(atoi(digits))
}

/// The book slot `slot` (1-based) of the player's book, or the pet's.
pub(super) fn book_slot_id(lua: &Lua, slot: i64, pet: bool) -> u32 {
    let Some(i) = slot.checked_sub(1).and_then(|i| usize::try_from(i).ok()) else { return 0 };
    let Some(model) = lua.app_data_ref::<crate::script::Model>() else { return 0 };
    if pet {
        crate::script::pet::book_now(lua, &model).slots.get(i).map_or(0, |s| s.spell_id)
    } else {
        crate::script::spellbook::player_ids(lua, &model).get(i).copied().unwrap_or(0)
    }
}

/// `ResolveLuaArgsToSpellID`, the shape of `GetSpellInfo`, `GetSpellLink` and `IsPassiveSpell`:
/// a string is a link or a name in the books, a number with a string after it a book slot
/// (`"pet"` the pet's), a number alone the id. Anything else raises. Answers the id (0 for none)
/// and whether the pet is the caster, which only the slot form sets.
pub(super) fn resolve_info_args(lua: &Lua, a1: &Value, a2: &Value, usage: &str) -> mlua::Result<(u32, bool)> {
    if let Value::String(s) = a1 {
        let b = s.as_bytes();
        let from_link = spell_id_from_link(&b);
        return Ok(if from_link > 0 { (from_link, false) } else { (name_to_spell(lua, &b).0, false) });
    }
    let Some(n) = crate::script::binding_abi::is_number(lua, a1.clone()) else {
        return Err(mlua::Error::RuntimeError(usage.to_string()));
    };
    let n = if n.is_finite() { n as i64 } else { 0 };
    if let Value::String(book) = a2 {
        let pet = book.as_bytes().eq_ignore_ascii_case(b"pet");
        return Ok((book_slot_id(lua, n, pet), pet));
    }
    Ok((as_id(n), false))
}

const INFO_USAGE: &str = "Usage: GetSpellInfo(spellID | \"name\" | link) or GetSpellInfo(slot, bookType)";

fn c_row(lua: &Lua, v: &Value) -> Option<(u32, &'static SpellRow)> {
    let id = resolve_spell_id(lua, v);
    row(id).map(|r| (id, r))
}

/// `|cff71d5ff|Hspell:ID:0|h[Name]|h|r`; `None` for an unknown spell.
fn spell_link(id: u32) -> Option<String> {
    let r = row(id)?;
    Some(format!("|cff71d5ff|Hspell:{id}:0|h[{}]|h|r", r.name))
}

/// `EnumerateTracking` (`spell/Tracking.cpp`): the player's book slots (1-based) and spells whose
/// record applies a Track Creatures (44), Resources (45) or Stealthed (151) aura, in book order.
fn trackers(lua: &Lua) -> Vec<(usize, u32)> {
    let Some(model) = lua.app_data_ref::<crate::script::Model>() else { return Vec::new() };
    crate::script::spellbook::player_ids(lua, &model)
        .into_iter()
        .enumerate()
        .filter(|&(_, id)| row(id).is_some_and(|r| r.auras.iter().any(|a| matches!(a.0, 44 | 45 | 151))))
        .map(|(i, id)| (i + 1, id))
        .collect()
}

/// The entry at 1-based `index` of [`trackers`].
fn tracker_at(lua: &Lua, index: f64) -> Option<(usize, u32)> {
    let i = usize::try_from(index as i64).ok()?.checked_sub(1)?;
    trackers(lua).get(i).copied()
}

fn install_tracking(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set("GetNumTrackingTypes", lua.create_function(|lua, ()| Ok(trackers(lua).len()))?)?;
    // (name, texture, active, "spell", spellID): the active tracker shows its active icon when it
    // has one.
    g.set(
        "GetTrackingInfo",
        lua.create_function(|lua, index: Value| {
            let Some(n) = crate::script::binding_abi::is_number(lua, index) else {
                return Err(mlua::Error::RuntimeError("Usage: GetTrackingInfo(index)".into()));
            };
            let Some((id, r)) = tracker_at(lua, n).and_then(|(_, id)| Some((id, row(id)?))) else {
                return Ok(MultiValue::new());
            };
            let active = lua
                .app_data_ref::<crate::script::Model>()
                .is_some_and(|m| m.tracking.as_ref().is_some_and(|t| t.spell_id == id));
            let icon = r.active_icon.as_ref().filter(|_| active).or(r.icon.as_ref());
            let text = |s: &str| lua.create_string(s).map(Value::String);
            Ok(MultiValue::from_vec(vec![
                text(&r.name)?,
                icon.map_or(Ok(Value::Nil), |i| text(i))?,
                if active { Value::Number(1.0) } else { Value::Nil },
                text("spell")?,
                Value::Number(f64::from(id)),
            ]))
        })?,
    )?;
    // __classicapi_tracking_slot(index) -> the tracker's book slot, for SetTracking.
    g.set(
        "__classicapi_tracking_slot",
        lua.create_function(|lua, index: f64| Ok(tracker_at(lua, index).map(|(slot, _)| slot)))?,
    )
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    install_tracking(lua)?;
    lua.globals().set("__classicapi_spell_stops", lua.create_function(|_, id: u32| Ok(spell_stops(id)))?)?;
    lua.globals().set(
        "__classicapi_cast_strip",
        lua.create_function(|_, (id, i, s): (u32, u32, u32)| Ok(cast_strip(id, (i, s))))?,
    )?;
    // __classicapi_spell_resurrects(id): a resurrect effect, RESURRECT (18) or RESURRECT_NEW (113).
    lua.globals().set(
        "__classicapi_spell_resurrects",
        lua.create_function(|_, id: u32| Ok(row(id).is_some_and(|r| r.effects.iter().any(|&e| e == 18 || e == 113))))?,
    )?;
    // __classicapi_reactive_usable() -> spellID...: the reactive list's usable entries.
    lua.globals().set(
        "__classicapi_reactive_usable",
        lua.create_function(|_, ()| Ok(mlua::Variadic::from_iter(REACTIVE_USABLE.lock().unwrap().iter().copied())))?,
    )?;
    // __classicapi_fits_family(id, family, flagsLo, flagsHi): the spell is of the family with any
    // of the flags (`IsFitToFamily`).
    lua.globals().set(
        "__classicapi_fits_family",
        lua.create_function(|_, (id, family, lo, hi): (u32, u32, u32, u32)| {
            let mask = u64::from(lo) | (u64::from(hi) << 32);
            Ok(row(id).is_some_and(|r| r.family.0 == family && r.family.1 & mask != 0))
        })?,
    )?;
    lua.globals().set(
        "__classicapi_spell_family",
        lua.create_function(|_, id: u32| Ok(row(id).map(|r| r.family.0)))?,
    )?;
    // __classicapi_control_effects(id) -> type, mechanic, ...: each effect whose aura is a loss
    // of control (lossofcontrol/Info.cpp TypeForAura), its type and mechanic (the spell's when
    // the effect has none), in effect order, with the effect index first: index, type, mechanic.
    lua.globals().set(
        "__classicapi_control_effects",
        lua.create_function(|_, id: u32| {
            let mut out = mlua::Variadic::new();
            let Some(r) = row(id) else { return Ok(out) };
            for i in 0..3 {
                let t = match r.auras[i].0 {
                    2 => 1,
                    5 => 2,
                    6 => 3,
                    7 => 4,
                    12 => 5,
                    25 => 6,
                    26 => 7,
                    27 => 8,
                    60 => 9,
                    67 => 10,
                    _ => continue,
                };
                let m = if r.effect_mechanics[i] != 0 { r.effect_mechanics[i] } else { r.mechanic };
                out.push(i as u32);
                out.push(t);
                out.push(m);
            }
            Ok(out)
        })?,
    )?;
    lua.globals().set(
        "__classicapi_prevention",
        lua.create_function(|_, id: u32| Ok(row(id).map(|r| r.prevention_type)))?,
    )?;
    // C_Spell: the later clients' spell readers, by id or name, over Spell.dbc. Casting state and
    // cooldowns of other units are not known to this half yet: those answer nil.
    let c = lua.create_table()?;
    c.set(
        "GetSpellName",
        lua.create_function(|lua, spell: Value| Ok(c_row(lua, &spell).map(|(_, r)| r.name.clone())))?,
    )?;
    // (spell/EffectMechanic.cpp) The three effect mechanics as an array, nil for an unknown spell.
    c.set(
        "GetSpellEffectMechanics",
        lua.create_function(|lua, spell: Value| {
            let Some((_, r)) = c_row(lua, &spell) else { return Ok(None) };
            let t = lua.create_table()?;
            for (i, m) in r.effect_mechanics.iter().enumerate() {
                t.raw_set(i + 1, *m)?;
            }
            Ok(Some(t))
        })?,
    )?;
    // (spell/EffectInfo.cpp) The three effects' raw columns, an effect the spell lacks all zeros;
    // nothing for an unknown spell.
    c.set(
        "GetSpellEffectInfo",
        lua.create_function(|lua, spell: Value| {
            let Some((_, r)) = c_row(lua, &spell) else { return Ok(MultiValue::new()) };
            let t = lua.create_table()?;
            for (i, e) in r.effect_info.iter().enumerate() {
                let row = lua.create_table()?;
                row.set("effect", e.effect)?;
                row.set("auraName", e.aura)?;
                row.set("basePoints", e.base_points)?;
                row.set("baseDice", e.base_dice)?;
                row.set("dieSides", e.die_sides)?;
                row.set("pointsPerLevel", e.points_per_level)?;
                row.set("dicePerLevel", e.dice_per_level)?;
                row.set("miscValue", e.misc_value)?;
                t.raw_set(i + 1, row)?;
            }
            Ok(MultiValue::from_vec(vec![Value::Table(t)]))
        })?,
    )?;
    c.set(
        "GetSpellSubtext",
        lua.create_function(|lua, spell: Value| Ok(c_row(lua, &spell).map(|(_, r)| r.rank.clone())))?,
    )?;
    // (iconID, originalIconID): the shown icon, then the spell's own.
    c.set(
        "GetSpellTexture",
        lua.create_function(|lua, spell: Value| {
            let Some((id, r)) = c_row(lua, &spell) else { return Ok(MultiValue::new()) };
            let shown = read_info(lua, id, false).and_then(|i| i.live.shown_icon);
            if shown.is_none() && r.icon.is_none() {
                return Ok(MultiValue::new());
            }
            let s = |t: &Option<String>| -> mlua::Result<Value> {
                t.as_deref().map_or(Ok(Value::Nil), |t| lua.create_string(t).map(Value::String))
            };
            Ok(MultiValue::from_vec(vec![s(&shown)?, s(&r.icon)?]))
        })?,
    )?;
    c.set(
        "GetSpellLink",
        lua.create_function(|lua, spell: Value| {
            let Some(link) = spell_link(resolve_spell_id(lua, &spell)) else { return Ok(MultiValue::new()) };
            Ok(MultiValue::from_vec(vec![Value::String(lua.create_string(link)?)]))
        })?,
    )?;
    // The table form: the positional values by name, the pet never the caster.
    c.set(
        "GetSpellInfo",
        lua.create_function(|lua, spell: Value| {
            let id = resolve_spell_id(lua, &spell);
            let Some(info) = read_info(lua, id, false) else { return Ok(MultiValue::new()) };
            let (cost, funnel) = info.cost();
            let t = lua.create_table()?;
            t.set("name", info.row.name.as_str())?;
            t.set("iconID", info.live.shown_icon.as_deref())?;
            t.set("originalIconID", info.row.icon.as_deref())?;
            t.set("castTime", info.cast_ms())?;
            t.set("minRange", info.live.range.0)?;
            t.set("maxRange", info.live.range.1)?;
            t.set("spellID", id)?;
            t.set("rank", info.row.rank.as_str())?;
            t.set("cost", cost)?;
            t.set("isFunnel", funnel)?;
            t.set("powerType", info.row.power.0 as i32)?;
            Ok(MultiValue::from_vec(vec![Value::Table(t)]))
        })?,
    )?;
    // GetSpellPowerCost(spell) -> { { type, name, cost, minCost, costPercent, ... } }
    c.set(
        "GetSpellPowerCost",
        lua.create_function(|lua, spell: Value| {
            let Some((_, r)) = c_row(lua, &spell) else { return Ok(None) };
            let (kind, cost, pct) = r.power;
            let t = lua.create_table()?;
            if cost > 0 || pct > 0 {
                let e = lua.create_table()?;
                e.set("type", kind)?;
                e.set("name", ["MANA", "RAGE", "FOCUS", "ENERGY", "HAPPINESS"].get(kind as usize).copied().unwrap_or("MANA"))?;
                e.set("cost", cost)?;
                e.set("minCost", cost)?;
                e.set("costPercent", pct)?;
                e.set("costPerSec", 0)?;
                e.set("hasRequiredAura", false)?;
                e.set("requiredAuraID", 0)?;
                t.raw_set(1, e)?;
            }
            Ok(Some(t))
        })?,
    )?;
    // __classicapi_is_trade_spell(spellID): the record carries SPELL_ATTR_TRADESPELL (0x20), a
    // profession recipe (SetHyperlink's enchant: links, tooltip/Hyperlink.cpp).
    lua.globals().set(
        "__classicapi_is_trade_spell",
        lua.create_function(|_, id: Value| {
            let id = match id {
                Value::Integer(i) => u32::try_from(i).unwrap_or(0),
                Value::Number(n) if n > 0.0 => n as u32,
                _ => 0,
            };
            Ok(row(id).is_some_and(|r| r.attributes & 0x20 != 0))
        })?,
    )?;
    c.set(
        "IsMountSpell",
        lua.create_function(|lua, spell: Value| Ok(c_row(lua, &spell).is_some_and(|(_, r)| r.mount)))?,
    )?;
    c.set(
        "IsNextMeleeSpell",
        lua.create_function(|lua, spell: Value| {
            Ok(c_row(lua, &spell).is_some_and(|(_, r)| r.attributes & (0x4 | 0x400) != 0))
        })?,
    )?;
    c.set(
        "IsSpellPassive",
        lua.create_function(|lua, spell: Value| {
            Ok(c_row(lua, &spell).map(|(_, r)| r.attributes & 0x40 != 0))
        })?,
    )?;
    c.set(
        "GetSpellSchool",
        lua.create_function(|lua, spell: Value| Ok(c_row(lua, &spell).map(|(_, r)| r.school_mask)))?,
    )?;
    // GetSpellReagents(spell) -> { { itemID, quantity }, ... }, nil for an unknown spell.
    c.set(
        "GetSpellReagents",
        lua.create_function(|lua, spell: Value| {
            let Some((_, r)) = c_row(lua, &spell) else { return Ok(None) };
            let t = lua.create_table()?;
            for (i, &(item, count)) in r.reagents.iter().enumerate() {
                let e = lua.create_table()?;
                e.set("itemID", item)?;
                e.set("quantity", count)?;
                t.raw_set(i + 1, e)?;
            }
            Ok(Some(t))
        })?,
    )?;
    lua.globals().set("C_Spell", c)?;
    // C_SpellBook.GetPlayerSpellsByAura(auraName) (spell/Info.cpp): the known spells, by id, with
    // an effect that applies the aura.
    let book: mlua::Table = match lua.globals().get::<Value>("C_SpellBook")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    book.set(
        "GetPlayerSpellsByAura",
        lua.create_function(|lua, aura: Value| {
            let Some(n) = crate::script::binding_abi::is_number(lua, aura) else {
                return Err(mlua::Error::RuntimeError(
                    "Usage: C_SpellBook.GetPlayerSpellsByAura(auraName)".into(),
                ));
            };
            let aura = if n.is_finite() { as_id(n as i64) } else { 0 };
            let t = lua.create_table()?;
            if aura != 0 {
                let known = known_spells(lua).into_iter();
                let with = known.filter(|&id| row(id).is_some_and(|r| r.effect_info.iter().any(|e| e.aura == aura)));
                for (i, id) in with.enumerate() {
                    t.raw_set(i + 1, id)?;
                }
            }
            Ok(t)
        })?,
    )?;
    lua.globals().set("C_SpellBook", book)?;

    let g = lua.globals();
    g.set(
        "GetSpellInfo",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            let (id, pet) = resolve_info_args(lua, &a1, &a2, INFO_USAGE)?;
            let Some(info) = read_info(lua, id, pet) else { return Ok(MultiValue::new()) };
            let (cost, funnel) = info.cost();
            let s = |t: &str| lua.create_string(t).map(Value::String);
            Ok(MultiValue::from_vec(vec![
                s(&info.row.name)?,
                s(&info.row.rank)?,
                match &info.live.shown_icon {
                    Some(icon) => s(icon)?,
                    None => Value::Nil,
                },
                Value::Number(f64::from(cost)),
                Value::Boolean(funnel),
                Value::Number(f64::from(info.row.power.0 as i32)),
                Value::Number(f64::from(info.cast_ms())),
                Value::Number(f64::from(info.live.range.0)),
                Value::Number(f64::from(info.live.range.1)),
                Value::Number(f64::from(id)),
            ]))
        })?,
    )?;
    // (link, spellID), in GetSpellInfo's argument shapes.
    g.set(
        "GetSpellLink",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            let (id, _) = resolve_info_args(lua, &a1, &a2, INFO_USAGE)?;
            let Some(link) = spell_link(id) else { return Ok(MultiValue::new()) };
            Ok(MultiValue::from_vec(vec![Value::String(lua.create_string(link)?), Value::Number(f64::from(id))]))
        })?,
    )?;
    g.set(
        "IsPassiveSpell",
        lua.create_function(|lua, (a1, a2): (Value, Value)| {
            let (id, _) = resolve_info_args(lua, &a1, &a2, INFO_USAGE)?;
            Ok(row(id).map_or_else(MultiValue::new, |r| MultiValue::from_vec(vec![Value::Boolean(r.attributes & 0x40 != 0)])))
        })?,
    )?;
    // (slot, "spell" | "pet"): the player's book first, then the pet's.
    g.set(
        "FindSpellBookSlotByID",
        lua.create_function(|lua, id: Value| {
            let Some(n) = crate::script::binding_abi::is_number(lua, id) else {
                return Err(mlua::Error::RuntimeError("Usage: FindSpellBookSlotByID(spellID)".into()));
            };
            let id = if n.is_finite() { n as i64 } else { 0 };
            if id <= 0 {
                return Ok(MultiValue::new());
            }
            let Some(model) = lua.app_data_ref::<crate::script::Model>() else { return Ok(MultiValue::new()) };
            let found = |i: usize, book: &str| -> mlua::Result<MultiValue> {
                Ok(MultiValue::from_vec(vec![Value::Number((i + 1) as f64), Value::String(lua.create_string(book)?)]))
            };
            let player = crate::script::spellbook::player_ids(lua, &model);
            if let Some(i) = player.iter().position(|&s| i64::from(s) == id) {
                return found(i, "spell");
            }
            let pet = crate::script::pet::book_now(lua, &model);
            match pet.slots.iter().position(|s| i64::from(s.spell_id) == id) {
                Some(i) => found(i, "pet"),
                None => Ok(MultiValue::new()),
            }
        })?,
    )
}
