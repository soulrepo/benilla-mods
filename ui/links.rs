//! ClassicAPI's tooltip link verbs and quest-cache probes (docs/API.md "GameTooltip", "Quest"):
//! `SetSpellByID`, the `spell:` and `quest:` legs of `SetHyperlink`, and
//! `C_QuestLog.RequestLoadQuestByID` / `GetQuestDetails` / `GetTitleForQuestID` /
//! `GetNumQuestObjectives` / `IsQuestDataCachedByID` (`ui/lua/links.lua`). The quest cache is the
//! app's template cache, mirrored here by `app/questlinks.rs` whenever it changes; a requested
//! miss is asked with the quest log's own query and answered with `QUEST_DATA_LOAD_RESULT`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use mlua::{Lua, Table, Value};

/// One cached quest template, as `GetQuestDetails` hands it out.
#[derive(Clone, Debug, Default)]
pub struct QuestRec {
    pub title: String,
    pub level: u32,
    pub tag: Option<String>,
    pub reward_money: u32,
    pub required_money: u32,
    pub money_max_level: u32,
    pub reward_spell: u32,
    pub src_item: u32,
    pub flags: u32,
    pub description: String,
    pub objectives: String,
    pub end_text: String,
    pub poi: (u32, f32, f32, u32),
    pub rewards: Vec<(u32, u32)>,
    pub choices: Vec<(u32, u32)>,
    /// kind ("monster", "object", "item"), id, count, text.
    pub requirements: Vec<(&'static str, u32, u32, String)>,
    /// The quest log's leaderboards in order (`Quest::Cache` rules): the event line and the
    /// reputation line carry no entry (`None`); creatures and objects, then items that are not the
    /// quest's own source item, carry kind and id.
    pub leaderboards: Vec<Option<(&'static str, u32)>>,
}

/// The quest cache by id.
pub static QUEST_CACHE: RwLock<Option<HashMap<u32, Arc<QuestRec>>>> = RwLock::new(None);
/// Ids asked for that are not cached yet, each with whether its asker
/// (`RequestLoadQuestByID`, not a quest link) wants `QUEST_DATA_LOAD_RESULT`.
pub static QUEST_WANT: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());

fn record(id: u32) -> Option<Arc<QuestRec>> {
    QUEST_CACHE.read().ok()?.as_ref()?.get(&id).cloned()
}

fn quest_id(v: &Value) -> Option<u32> {
    let n = match v {
        Value::Integer(i) => *i as f64,
        Value::Number(n) => *n,
        _ => return None,
    };
    (n >= 1.0 && n <= u32::MAX as f64).then_some(n as u32)
}

fn pairs(lua: &Lua, list: &[(u32, u32)]) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    for (i, (id, count)) in list.iter().filter(|(id, _)| *id != 0).enumerate() {
        let e = lua.create_table()?;
        e.set("id", *id)?;
        e.set("count", *count)?;
        t.set(i + 1, e)?;
    }
    Ok(t)
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // __classicapi_spell_tooltip(tooltip, spellID, isPet, showSubtext): the spell's tooltip, as
    // SetSpell builds it, for any id.
    g.set(
        "__classicapi_spell_tooltip",
        lua.create_function(|lua, (this, id, pet, rank): (Table, u32, bool, bool)| {
            let opts = crate::script::tooltip_spell::SpellRenderOpts {
                show_rank: rank,
                alt_caster: pet,
                ..Default::default()
            };
            crate::script::tooltip_spell::set_spell_by_id(lua, &this, id, None, opts)
        })?,
    )?;
    // __classicapi_quest_text(questID) -> title, objectives (expanded for the player) | nil.
    g.set(
        "__classicapi_quest_text",
        lua.create_function(|lua, id: Value| {
            let Some(r) = quest_id(&id).and_then(record) else { return Ok((None, None)) };
            let (_, objectives) = crate::script::quest_live::text(lua, "", &r.objectives);
            Ok((Some(r.title.clone()), Some(objectives)))
        })?,
    )?;
    // __classicapi_quest_cached(questID) -> bool, numObjectives | nil
    g.set(
        "__classicapi_quest_cached",
        lua.create_function(|_, id: Value| {
            Ok(match quest_id(&id).and_then(record) {
                Some(r) => (true, Some(r.leaderboards.len() as u32), Some(r.title.clone())),
                None => (false, None, None),
            })
        })?,
    )?;
    // __classicapi_quest_request(questID, wantsEvent) -> true when already cached; else queued
    // for the app.
    g.set(
        "__classicapi_quest_request",
        lua.create_function(|_, (id, event): (Value, bool)| {
            let Some(id) = quest_id(&id) else { return Ok(false) };
            if record(id).is_some() {
                return Ok(true);
            }
            if let Ok(mut w) = QUEST_WANT.lock() {
                match w.iter_mut().find(|e| e.0 == id) {
                    Some(e) => e.1 |= event,
                    None => w.push((id, event)),
                }
            }
            Ok(false)
        })?,
    )?;
    // __classicapi_quest_details(questID) -> C_QuestLog.GetQuestDetails's table | nil
    g.set(
        "__classicapi_quest_details",
        lua.create_function(|lua, id: Value| {
            let Some(qid) = quest_id(&id) else { return Ok(Value::Nil) };
            let Some(r) = record(qid) else { return Ok(Value::Nil) };
            let t = lua.create_table()?;
            t.set("questID", qid)?;
            t.set("title", r.title.as_str())?;
            t.set("level", r.level)?;
            if let Some(tag) = &r.tag {
                t.set("questType", tag.as_str())?;
            }
            t.set("rewardMoney", r.reward_money)?;
            t.set("requiredMoney", r.required_money)?;
            t.set("rewardMoneyAtMaxLevel", r.money_max_level)?;
            t.set("rewardSpellID", r.reward_spell)?;
            t.set("srcItemID", r.src_item)?;
            t.set("questFlags", r.flags)?;
            t.set("isSharable", r.flags & 0x08 != 0)?;
            t.set("description", r.description.as_str())?;
            t.set("objectives", r.objectives.as_str())?;
            t.set("endText", r.end_text.as_str())?;
            if r.poi.0 != 0 {
                let p = lua.create_table()?;
                p.set("mapID", r.poi.0)?;
                p.set("x", r.poi.1)?;
                p.set("y", r.poi.2)?;
                p.set("opt", r.poi.3)?;
                t.set("poi", p)?;
            }
            t.set("rewardItems", pairs(lua, &r.rewards)?)?;
            t.set("choiceItems", pairs(lua, &r.choices)?)?;
            let reqs = lua.create_table()?;
            for (i, (kind, id, count, text)) in r.requirements.iter().enumerate() {
                let e = lua.create_table()?;
                e.set("kind", *kind)?;
                e.set("id", *id)?;
                e.set("count", *count)?;
                e.set("text", text.as_str())?;
                reqs.set(i + 1, e)?;
            }
            t.set("requirements", reqs)?;
            Ok(Value::Table(t))
        })?,
    )?;
    // __classicapi_leaderboard(questID, index) -> id, kind | nil.
    lua.globals().set(
        "__classicapi_leaderboard",
        lua.create_function(|_, (id, index): (Value, i64)| {
            let entry = quest_id(&id)
                .and_then(record)
                .and_then(|r| r.leaderboards.get(usize::try_from(index - 1).ok()?).copied().flatten());
            Ok(match entry {
                Some((kind, id)) => (Some(id), Some(kind)),
                None => (None, None),
            })
        })?,
    )?;
    Ok(())
}
