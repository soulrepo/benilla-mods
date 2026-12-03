//! nampower's spell record readers over the client's Spell.dbc: `GetSpellRecField`,
//! `GetSpellNameAndRankForId`, and the (name, rank) to id map the spellbook helpers use.

use std::collections::HashMap;
use std::sync::OnceLock;

use mlua::{Lua, MultiValue, Value};

/// The `Spell.dbc` columns nampower names that the installed addons read.
pub struct SpellRec {
    pub name: String,
    pub rank: String,
    pub school: u32,
    pub mechanic: u32,
    pub attributes: u32,
    pub attributes_ex: u32,
    pub attributes_ex3: u32,
    pub power_type: u32,
    pub mana_cost: u32,
    pub range_index: u32,
    pub casting_time_index: u32,
    pub duration_index: u32,
    pub stack_amount: u32,
    pub spell_family: u32,
    pub spell_family_flags: u64,
    pub recovery_ms: u32,
    pub category_recovery_ms: u32,
    /// `SpellDuration.dbc`'s base, ms; 0 for none.
    pub duration_ms: i32,
    /// The icon's path (`Interface\Icons\…`) and its `SpellIcon.dbc` id.
    pub icon: Option<String>,
    pub icon_id: u32,
    pub effect_apply_aura: [u32; 3],
    pub effect_implicit_target_a: [u32; 3],
    /// `SpellRange.dbc`'s min and max, yards.
    pub range: (f32, f32),
}

struct Table {
    rows: HashMap<u32, SpellRec>,
    /// (lower-case name, rank text) to its id.
    by_name_rank: HashMap<(String, String), u32>,
}

static SPELLS: OnceLock<Table> = OnceLock::new();

/// Seat the table (the mod's `app/mod.rs`); a second call is ignored.
pub fn set_spells(rows: HashMap<u32, SpellRec>) {
    let mut by_name_rank = HashMap::new();
    for (id, r) in &rows {
        // Several rows can share a name and rank (an NPC copy); keep the lowest id, the player's.
        let e = by_name_rank.entry((r.name.to_lowercase(), r.rank.clone())).or_insert(*id);
        if *id < *e {
            *e = *id;
        }
    }
    let _ = SPELLS.set(Table { rows, by_name_rank });
}

/// A spell's base duration in ms (SpellDuration.dbc), 0 for none or an unknown spell.
pub fn duration_ms(id: u32) -> i32 {
    rec(id).map_or(0, |r| r.duration_ms)
}

/// A spell row, for the scripts' Rust helpers.
pub(super) fn rec(id: u32) -> Option<&'static SpellRec> {
    SPELLS.get()?.rows.get(&id)
}

static ICON_PATHS: OnceLock<HashMap<u32, String>> = OnceLock::new();

/// Seat `SpellIcon.dbc`'s paths (the mod's app half).
pub fn set_icon_paths(paths: HashMap<u32, String>) {
    let _ = ICON_PATHS.set(paths);
}

/// The path of a `SpellIcon.dbc` id.
pub(super) fn icon_path(icon_id: u32) -> Option<&'static str> {
    ICON_PATHS.get()?.get(&icon_id).map(String::as_str)
}

/// Spell.dbc's whole rows, as nampower reads the client's `SpellRec` (`game.hpp`), and the string
/// block their localized names point into.
static RAW: OnceLock<(HashMap<u32, Box<[u32]>>, Vec<u8>)> = OnceLock::new();

/// Seat Spell.dbc's rows and string block (the mod's app half).
pub fn set_spell_raw(rows: HashMap<u32, Box<[u32]>>, strings: Vec<u8>) {
    let _ = RAW.set((rows, strings));
}

#[derive(Clone, Copy)]
enum F {
    /// Every 32-bit column reaches Lua signed (the installed DLL's answers: `attributesEx`
    /// -1879048192, `stanceBarOrder` -1).
    I32,
    F32,
    U64,
}

/// nampower's `spellRecFields` and `spellRecArrayFields` (`dbc_fields.cpp`): name, column,
/// count (1 for a plain field), type.
const SPELL_FIELDS: &[(&str, usize, usize, F)] = &[
    ("id", 0, 1, F::I32), ("school", 1, 1, F::I32), ("category", 2, 1, F::I32),
    ("castUI", 3, 1, F::I32), ("dispel", 4, 1, F::I32), ("mechanic", 5, 1, F::I32),
    ("attributes", 6, 1, F::I32), ("attributesEx", 7, 1, F::I32), ("attributesEx2", 8, 1, F::I32),
    ("attributesEx3", 9, 1, F::I32), ("attributesEx4", 10, 1, F::I32), ("stances", 11, 1, F::I32),
    ("stancesNot", 12, 1, F::I32), ("targets", 13, 1, F::I32), ("targetCreatureType", 14, 1, F::I32),
    ("requiresSpellFocus", 15, 1, F::I32), ("casterAuraState", 16, 1, F::I32),
    ("targetAuraState", 17, 1, F::I32), ("castingTimeIndex", 18, 1, F::I32),
    ("recoveryTime", 19, 1, F::I32), ("categoryRecoveryTime", 20, 1, F::I32),
    ("interruptFlags", 21, 1, F::I32), ("auraInterruptFlags", 22, 1, F::I32),
    ("channelInterruptFlags", 23, 1, F::I32), ("procFlags", 24, 1, F::I32),
    ("procChance", 25, 1, F::I32), ("procCharges", 26, 1, F::I32), ("maxLevel", 27, 1, F::I32),
    ("baseLevel", 28, 1, F::I32), ("spellLevel", 29, 1, F::I32), ("durationIndex", 30, 1, F::I32),
    ("powerType", 31, 1, F::I32), ("manaCost", 32, 1, F::I32), ("manaCostPerlevel", 33, 1, F::I32),
    ("manaPerSecond", 34, 1, F::I32), ("manaPerSecondPerLevel", 35, 1, F::I32),
    ("rangeIndex", 36, 1, F::I32), ("speed", 37, 1, F::F32), ("modalNextSpell", 38, 1, F::I32),
    ("stackAmount", 39, 1, F::I32), ("equippedItemClass", 58, 1, F::I32),
    ("equippedItemSubClassMask", 59, 1, F::I32), ("equippedItemInventoryTypeMask", 60, 1, F::I32),
    ("spellVisual", 115, 1, F::I32), ("spellVisual2", 116, 1, F::I32), ("spellIconID", 117, 1, F::I32),
    ("activeIconID", 118, 1, F::I32), ("spellPriority", 119, 1, F::I32),
    ("manaCostPercentage", 156, 1, F::I32), ("startRecoveryCategory", 157, 1, F::I32),
    ("startRecoveryTime", 158, 1, F::I32), ("maxTargetLevel", 159, 1, F::I32),
    ("spellFamilyName", 160, 1, F::I32), ("spellFamilyFlags", 161, 1, F::U64),
    ("maxAffectedTargets", 163, 1, F::I32), ("dmgClass", 164, 1, F::I32),
    ("preventionType", 165, 1, F::I32), ("stanceBarOrder", 166, 1, F::I32),
    ("minFactionId", 170, 1, F::I32), ("minReputation", 171, 1, F::I32),
    ("requiredAuraVision", 172, 1, F::I32),
];
const SPELL_ARRAYS: &[(&str, usize, usize, F)] = &[
    ("totem", 40, 2, F::I32), ("reagent", 42, 8, F::I32), ("reagentCount", 50, 8, F::I32),
    ("effect", 61, 3, F::I32), ("effectDieSides", 64, 3, F::I32), ("effectBaseDice", 67, 3, F::I32),
    ("effectDicePerLevel", 70, 3, F::F32), ("effectRealPointsPerLevel", 73, 3, F::F32),
    ("effectBasePoints", 76, 3, F::I32), ("effectMechanic", 79, 3, F::I32),
    ("effectImplicitTargetA", 82, 3, F::I32), ("effectImplicitTargetB", 85, 3, F::I32),
    ("effectRadiusIndex", 88, 3, F::I32), ("effectApplyAuraName", 91, 3, F::I32),
    ("effectAmplitude", 94, 3, F::I32), ("effectMultipleValue", 97, 3, F::F32),
    ("effectChainTarget", 100, 3, F::I32), ("effectItemType", 103, 3, F::I32),
    ("effectMiscValue", 106, 3, F::I32), ("effectTriggerSpell", 109, 3, F::I32),
    ("effectPointsPerComboPoint", 112, 3, F::F32), ("dmgMultiplier", 167, 3, F::F32),
];
/// The localized strings, each its enUS column (the client's language 0).
const SPELL_STRINGS: &[(&str, usize)] = &[("name", 120), ("rank", 129), ("description", 138), ("tooltip", 147)];

fn cell(row: &[u32], col: usize, kind: F) -> Value {
    let w = row.get(col).copied().unwrap_or(0);
    match kind {
        F::I32 => Value::Integer(i64::from(w as i32)),
        F::F32 => Value::Number(f64::from(f32::from_bits(w))),
        F::U64 => {
            let hi = row.get(col + 1).copied().unwrap_or(0);
            Value::Number((u64::from(hi) << 32 | u64::from(w)) as f64)
        }
    }
}

fn raw_str(strings: &[u8], at: u32) -> &[u8] {
    let at = (at as usize).min(strings.len());
    let end = strings[at..].iter().position(|b| *b == 0).map_or(strings.len(), |e| at + e);
    &strings[at..end]
}

/// `n` 32-bit columns of a spell's row from `col`, empty for an unknown spell (the app half).
pub fn raw_cols(id: u32, col: usize, n: usize) -> Vec<u32> {
    raw_row(id).and_then(|(r, _)| r.get(col..col + n)).map(<[u32]>::to_vec).unwrap_or_default()
}

/// One 32-bit column of a spell's row, as nampower reads the client's `SpellRec`.
pub(super) fn raw_col(id: u32, col: usize) -> Option<u32> {
    raw_row(id)?.0.get(col).copied()
}

fn raw_row(id: u32) -> Option<(&'static [u32], &'static [u8])> {
    let (rows, strings) = RAW.get()?;
    Some((rows.get(&id)?, strings))
}

fn array_table(lua: &Lua, row: &[u32], col: usize, n: usize, kind: F) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    for i in 0..n {
        t.raw_set(i + 1, cell(row, col + i, kind))?;
    }
    Ok(t)
}

/// `lua_isnumber`: a number, or a string that reads as one; its value truncated as C's cast.
fn number_arg(v: &Value) -> Option<f64> {
    match v {
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        Value::String(s) => s.to_str().ok()?.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn as_u32(n: f64) -> u32 {
    (n as i64) as u32
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();

    // GetSpellRecField(spellId, fieldName[, copy]): one SpellRec field; nil for an id with no
    // record; "Unknown field name" for a name nampower does not have.
    g.set(
        "GetSpellRecField",
        lua.create_function(|lua, args: MultiValue| {
            const USAGE: &str = "Usage: GetSpellRecField(spellId, fieldName, [copy])";
            let a: Vec<Value> = args.into_iter().collect();
            let id = a.first().and_then(number_arg).ok_or_else(|| mlua::Error::runtime(USAGE))?;
            let name = match a.get(1) {
                Some(Value::String(s)) => s.to_string_lossy().to_string(),
                Some(Value::Integer(i)) => i.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                _ => return Err(mlua::Error::runtime(USAGE)),
            };
            let Some((row, strings)) = raw_row(as_u32(id)) else { return Ok(Value::Nil) };
            if let Some(&(_, col, _, kind)) = SPELL_FIELDS.iter().find(|f| f.0 == name) {
                return Ok(cell(row, col, kind));
            }
            if let Some(&(_, col, n, kind)) = SPELL_ARRAYS.iter().find(|f| f.0 == name) {
                return Ok(Value::Table(array_table(lua, row, col, n, kind)?));
            }
            if let Some(&(_, col)) = SPELL_STRINGS.iter().find(|f| f.0 == name) {
                return Ok(Value::String(lua.create_string(raw_str(strings, row[col]))?));
            }
            Err(mlua::Error::runtime("Unknown field name"))
        })?,
    )?;

    // GetSpellRec(spellId[, copy]): the whole SpellRec as a table; nil for an id with none.
    g.set(
        "GetSpellRec",
        lua.create_function(|lua, args: MultiValue| {
            let id = args
                .front()
                .and_then(number_arg)
                .ok_or_else(|| mlua::Error::runtime("Usage: GetSpellRec(spellId, [copy])"))?;
            let Some((row, strings)) = raw_row(as_u32(id)) else { return Ok(Value::Nil) };
            let t = lua.create_table()?;
            for &(name, col, _, kind) in SPELL_FIELDS {
                t.set(name, cell(row, col, kind))?;
            }
            for &(name, col) in SPELL_STRINGS {
                t.set(name, lua.create_string(raw_str(strings, row[col]))?)?;
            }
            for &(name, col, n, kind) in SPELL_ARRAYS {
                t.set(name, array_table(lua, row, col, n, kind)?)?;
            }
            Ok(Value::Table(t))
        })?,
    )?;

    // GetSpellNameAndRankForId(spellId) -> name, rank; "Spell not found" for an id with none.
    g.set(
        "GetSpellNameAndRankForId",
        lua.create_function(|lua, args: MultiValue| {
            let id = args
                .front()
                .and_then(number_arg)
                .ok_or_else(|| mlua::Error::runtime("Usage: GetSpellNameAndRankForId(spellId)"))?;
            let Some((row, strings)) = raw_row(as_u32(id)) else {
                return Err(mlua::Error::runtime("Spell not found"));
            };
            Ok(MultiValue::from_vec(vec![
                Value::String(lua.create_string(raw_str(strings, row[120]))?),
                Value::String(lua.create_string(raw_str(strings, row[129]))?),
            ]))
        })?,
    )?;

    // __nampower_id(name, rank): the id of a spellbook row's (name, rank), for the Lua half.
    g.set(
        "__nampower_id",
        lua.create_function(|_, (name, rank): (String, Option<String>)| {
            Ok(SPELLS.get().and_then(|t| {
                t.by_name_rank
                    .get(&(name.to_lowercase(), rank.unwrap_or_default()))
                    .copied()
            }))
        })?,
    )?;
    Ok(())
}
