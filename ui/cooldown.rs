//! nampower's cooldown readers (`nampower/cooldown_scripts.cpp`): `GetSpellIdCooldown`,
//! `GetItemIdCooldown` and the detail table `GetTrinketCooldown` pushes, read off the client's
//! `SpellHistory` list as `GetCooldownFromSpellHistory` reads it. The app half publishes the list
//! ([`HISTORY`]) with each node's starts on the `GetTime` clock.

use std::sync::Mutex;

use mlua::{Lua, MultiValue, Table, Value};

/// One `SpellHistory` node: spell, item, recovery start (s) and ms, category, category start (s)
/// and ms, held, GCD category and ms.
#[derive(Clone, Copy, Debug)]
pub struct Node {
    pub spell_id: u32,
    pub item_id: u32,
    pub recovery_start: f64,
    pub recovery_ms: u32,
    pub category: u32,
    pub category_start: f64,
    pub category_ms: u32,
    pub on_hold: bool,
    pub gcd_category: u32,
    pub gcd_ms: u32,
}

pub static HISTORY: Mutex<Vec<Node>> = Mutex::new(Vec::new());

#[derive(Default, Clone, Copy)]
struct Detail {
    is_on_cooldown: bool,
    cooldown_remaining_ms: u32,
    item_id: u32,
    item_has_active_spell: bool,
    item_active_spell_id: u32,
    individual_start_ms: u64,
    individual_duration_ms: u32,
    individual_remaining_ms: u32,
    is_on_individual: bool,
    category_id: u32,
    category_start_ms: u64,
    category_duration_ms: u32,
    category_remaining_ms: u32,
    is_on_category: bool,
    gcd_category_id: u32,
    gcd_category_start_ms: u64,
    gcd_category_duration_ms: u32,
    gcd_category_remaining_ms: u32,
    is_on_gcd: bool,
}

/// The item's five spell blocks: (spellID, spellCooldown, spellCategory, spellCategoryCooldown).
fn item_spells(id: u32) -> Option<[(u32, i32, i32, i32); 5]> {
    let items = super::data::ITEMS.read().ok()?;
    let rec = items.as_ref()?.get(&id)?;
    let col = |k: &str, i: usize| match rec.get(k) {
        Some(super::data::Field::Arr(a)) => a.get(i).copied().unwrap_or(0.0),
        _ => 0.0,
    };
    Some(std::array::from_fn(|i| {
        (
            col("spellID", i) as u32,
            col("spellCooldown", i) as i32,
            col("spellCategory", i) as i32,
            col("spellCategoryCooldown", i) as i32,
        )
    }))
}

fn non_negative(ms: i32) -> u32 {
    ms.max(0) as u32
}

/// `GetCooldownFromSpellHistory(spellId, itemId, itemCategoryOverride)`.
fn from_history(now_ms: u64, spell_id: u32, item_id: u32, category_override: u32) -> Detail {
    let mut d = Detail::default();
    let Some(recovery) = super::spell::raw_col(spell_id, 19) else { return d };
    let category_recovery = super::spell::raw_col(spell_id, 20).unwrap_or(0);
    let start_recovery = super::spell::raw_col(spell_id, 158).unwrap_or(0);
    let spell_category = super::spell::raw_col(spell_id, 2).unwrap_or(0);
    let start_category = super::spell::raw_col(spell_id, 157).unwrap_or(0);
    d.item_id = item_id;
    d.individual_duration_ms = recovery;
    d.category_duration_ms = category_recovery;
    d.gcd_category_duration_ms = start_recovery;
    let category = if category_override != 0 { category_override } else { spell_category };
    d.category_id = category;
    d.gcd_category_id = start_category;
    let now = now_ms & 0xFFFF_FFFF;
    let nodes = HISTORY.lock().map(|h| h.clone()).unwrap_or_default();
    let ms = |s: f64| (s * 1000.0).max(0.0) as u64 & 0xFFFF_FFFF;
    for e in &nodes {
        if e.spell_id == spell_id && e.item_id == item_id && (e.recovery_ms != 0 || e.on_hold) {
            let start = if e.on_hold { now } else { ms(e.recovery_start) };
            let end = start + u64::from(e.recovery_ms);
            if end > now {
                d.individual_start_ms = start;
                d.individual_duration_ms = e.recovery_ms;
                d.individual_remaining_ms = (end - now) as u32;
                d.is_on_individual = true;
            }
        }
        if e.category_ms != 0 && e.category == category && category != 0 {
            let start = if e.on_hold { now } else { ms(e.category_start) };
            let end = start + u64::from(e.category_ms);
            if end > now {
                d.category_id = e.category;
                d.category_start_ms = start;
                d.category_duration_ms = e.category_ms;
                d.category_remaining_ms = (end - now) as u32;
                d.is_on_category = true;
            }
        }
        if e.gcd_category == start_category && e.gcd_ms != 0 && start_category != 0 {
            let start = if e.on_hold { now } else { ms(e.recovery_start) };
            let end = start + u64::from(e.gcd_ms);
            if end > now {
                d.gcd_category_id = e.gcd_category;
                d.gcd_category_start_ms = start;
                d.gcd_category_duration_ms = e.gcd_ms;
                d.gcd_category_remaining_ms = (end - now) as u32;
                d.is_on_gcd = true;
            }
        }
    }
    d.is_on_cooldown = d.is_on_individual || d.is_on_category || d.is_on_gcd;
    d.cooldown_remaining_ms = d
        .individual_remaining_ms
        .max(d.category_remaining_ms)
        .max(d.gcd_category_remaining_ms);
    if item_id > 0 {
        if let Some(blocks) = item_spells(item_id) {
            for (id, cd, _, cat_cd) in blocks {
                let (cd, cat_cd) = (non_negative(cd), non_negative(cat_cd));
                if cd > 0 || cat_cd > 0 {
                    d.item_has_active_spell = true;
                    d.item_active_spell_id = id;
                    d.individual_duration_ms = cd;
                    d.category_duration_ms = cat_cd;
                    return d;
                }
            }
            d.gcd_category_duration_ms = 0;
            d.gcd_category_id = 0;
        }
    }
    d
}

/// `GetItemCooldownDetail(itemId)`: the item's spell blocks, the one with the longest remainder.
fn item_detail(now_ms: u64, item_id: u32) -> Detail {
    let Some(blocks) = item_spells(item_id) else {
        return from_history(now_ms, 0, item_id, 0);
    };
    let mut best = Detail::default();
    let mut longest = 0;
    for (spell, _, _, _) in blocks {
        if spell == 0 {
            continue;
        }
        // GetItemSpellCooldownDetail
        let Some((_, cd, cat, cat_cd)) = blocks.iter().copied().find(|b| b.0 == spell) else { continue };
        let mut d = from_history(now_ms, spell, item_id, cat as u32);
        let (cd, cat_cd) = (non_negative(cd), non_negative(cat_cd));
        if cd > 0 || cat_cd > 0 {
            d.item_has_active_spell = true;
            d.item_active_spell_id = spell;
            d.individual_duration_ms = cd;
            d.category_duration_ms = cat_cd;
        } else {
            d.gcd_category_duration_ms = 0;
            d.gcd_category_id = 0;
        }
        if d.cooldown_remaining_ms >= longest {
            longest = d.cooldown_remaining_ms;
            best = d;
        }
    }
    best
}

/// A spell's own cooldown still to run (ms) at `now_ms` on the GetTime clock, for the app half's
/// cooldown queue (GetRemainingCooldownForSpell).
pub fn remaining_ms(spell: u32, now_ms: u64) -> u32 {
    from_history(now_ms, spell, 0, 0).cooldown_remaining_ms
}

fn push(lua: &Lua, d: &Detail) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let b = |v: bool| i64::from(v);
    t.set("isOnCooldown", b(d.is_on_cooldown))?;
    t.set("cooldownRemainingMs", d.cooldown_remaining_ms)?;
    t.set("itemId", d.item_id)?;
    t.set("itemHasActiveSpell", b(d.item_has_active_spell))?;
    t.set("itemActiveSpellId", d.item_active_spell_id)?;
    t.set("individualStartS", d.individual_start_ms as f64 / 1000.0)?;
    t.set("individualDurationMs", d.individual_duration_ms)?;
    t.set("individualRemainingMs", d.individual_remaining_ms)?;
    t.set("isOnIndividualCooldown", b(d.is_on_individual))?;
    t.set("categoryId", d.category_id)?;
    t.set("categoryStartS", d.category_start_ms as f64 / 1000.0)?;
    t.set("categoryDurationMs", d.category_duration_ms)?;
    t.set("categoryRemainingMs", d.category_remaining_ms)?;
    t.set("isOnCategoryCooldown", b(d.is_on_category))?;
    t.set("gcdCategoryId", d.gcd_category_id)?;
    t.set("gcdCategoryStartS", d.gcd_category_start_ms as f64 / 1000.0)?;
    t.set("gcdCategoryDurationMs", d.gcd_category_duration_ms)?;
    t.set("gcdCategoryRemainingMs", d.gcd_category_remaining_ms)?;
    t.set("isOnGcdCategoryCooldown", b(d.is_on_gcd))?;
    Ok(t)
}

fn now_ms(lua: &Lua) -> u64 {
    (crate::script::clock::now(lua) * 1000.0).max(0.0) as u64
}

fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        Value::String(s) => s.to_str().ok()?.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    g.set(
        "GetSpellIdCooldown",
        lua.create_function(|lua, args: MultiValue| {
            let id = number(args.front()).ok_or_else(|| mlua::Error::runtime("Usage: GetSpellCooldown(spellId)"))?;
            push(lua, &from_history(now_ms(lua), (id as i64) as u32, 0, 0))
        })?,
    )?;
    g.set(
        "GetItemIdCooldown",
        lua.create_function(|lua, args: MultiValue| {
            let a = args.front();
            match (number(a), a) {
                (Some(id), _) => push(lua, &item_detail(now_ms(lua), (id as i64) as u32)),
                (None, Some(Value::String(_))) => Err(mlua::Error::runtime("Item name lookup not yet implemented")),
                _ => Err(mlua::Error::runtime("Usage: GetItemCooldown(itemId) or GetItemCooldown(itemName)")),
            }
        })?,
    )?;
    // __nampower_item_cooldown(itemId): the detail table, for GetTrinketCooldown's Lua half.
    g.set(
        "__nampower_item_cooldown",
        lua.create_function(|lua, id: u32| push(lua, &item_detail(now_ms(lua), id)))?,
    )?;
    Ok(())
}
