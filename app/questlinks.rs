//! Mirrors the quest template cache for ClassicAPI's quest probes and quest links
//! (`ui/links.rs`) whenever it changes, asks the server for each id `RequestLoadQuestByID`
//! queued, with the quest log's own query, and raises `QUEST_DATA_LOAD_RESULT(questID, true)` as
//! each lands. An id the server does not know is never answered, so it never fires (as the DLL).

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use benilla_ui::script::octo_mods::classicapi::links::{QuestRec, QUEST_CACHE, QUEST_WANT};
use benilla_ui::script::ScriptValue as V;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (sync, fire).chain());
}

const GO_BIT: u32 = 0x8000_0000;

fn rec(t: &benilla_protocol::messages::QuestTemplate, tags: Option<&crate::ui_quest_log::QuestTagNamesRes>) -> QuestRec {
    let (required_money, reward_money) =
        if t.money < 0 { (t.money.unsigned_abs(), 0) } else { (0, t.money as u32) };
    let mut requirements = Vec::new();
    for o in &t.objectives {
        if o.creature_or_go != 0 && o.required_count != 0 {
            let (kind, id) = if o.creature_or_go & GO_BIT != 0 {
                ("object", o.creature_or_go & !GO_BIT)
            } else {
                ("monster", o.creature_or_go)
            };
            requirements.push((kind, id, o.required_count, o.text.clone()));
        }
    }
    for o in &t.objectives {
        if o.item_id != 0 && o.item_count != 0 {
            // Item objectives have no text of their own (the `+0x14DC` texts are NPC/GO slots').
            requirements.push(("item", o.item_id, o.item_count, String::new()));
        }
    }
    // `Script_GetQuestLogLeaderBoard` (0x4e0110)'s walk: the event line, each NPC/GO slot, each
    // item slot that is not the source item (`0x4e04fa`), then reputation.
    let mut leaderboards = Vec::new();
    if !t.end_text.is_empty() {
        leaderboards.push(None);
    }
    for o in &t.objectives {
        if o.creature_or_go != 0 {
            leaderboards.push(Some(if o.creature_or_go & GO_BIT != 0 {
                ("object", o.creature_or_go & !GO_BIT)
            } else {
                ("monster", o.creature_or_go)
            }));
        }
    }
    for o in &t.objectives {
        if (o.item_id as i32) > 0 && o.item_id != t.src_item_id {
            leaderboards.push(Some(("item", o.item_id)));
        }
    }
    if t.rep_objective_faction != 0 {
        leaderboards.push(None);
    }
    QuestRec {
        title: t.title.clone(),
        leaderboards,
        level: t.level,
        tag: tags.and_then(|tags| tags.0.resolve(t.quest_type)).map(str::to_string),
        reward_money,
        required_money,
        money_max_level: t.money_max_level,
        reward_spell: t.reward_spell,
        src_item: t.src_item_id,
        flags: t.flags,
        description: t.details.clone(),
        objectives: t.objectives_text.clone(),
        end_text: t.end_text.clone(),
        poi: (t.point_map_id, t.point_x, t.point_y, t.point_opt),
        rewards: t.rewards.to_vec(),
        choices: t.choices.to_vec(),
        requirements,
    }
}

fn sync(
    quests: Option<Res<crate::ui_quest_log::QuestLog>>,
    tags: Option<Res<crate::ui_quest_log::QuestTagNamesRes>>,
    commands: Option<Res<crate::net::NetCommands>>,
    mut seen: Local<Option<u64>>,
) {
    let Some(quests) = quests else { return };
    let store = quests.template_store();
    if *seen != Some(store.generation()) {
        *seen = Some(store.generation());
        let map: HashMap<u32, Arc<QuestRec>> = store
            .iter()
            .filter(|(_, t)| !t.title.is_empty())
            .map(|(id, t)| (*id, Arc::new(rec(t, tags.as_deref()))))
            .collect();
        if let Ok(mut c) = QUEST_CACHE.write() {
            *c = Some(map);
        }
    }
    let wanted: Vec<(u32, bool)> = match QUEST_WANT.lock() {
        Ok(w) if !w.is_empty() => w.clone(),
        _ => return,
    };
    let mut landed = Vec::new();
    for (id, event) in wanted {
        let held = match &commands {
            Some(c) => quests.template(id, crate::query_cache::Ask::New(c)),
            None => quests.template(id, crate::query_cache::Ask::Read),
        };
        if held.is_some_and(|t| !t.title.is_empty()) && QUEST_CACHE.read().is_ok_and(|c| c.as_ref().is_some_and(|c| c.contains_key(&id))) {
            landed.push((id, event));
        }
    }
    if landed.is_empty() {
        return;
    }
    if let Ok(mut w) = QUEST_WANT.lock() {
        w.retain(|(id, _)| !landed.iter().any(|l| l.0 == *id));
    }
    if let Ok(mut l) = LANDED.lock() {
        l.extend(landed.iter().filter(|l| l.1).map(|l| l.0));
    }
}

/// Ids whose `QUEST_DATA_LOAD_RESULT` is owed: fired by [`fire`], which holds the VM alone (the
/// call host's access conflicts with the quest log's).
static LANDED: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

fn fire(mut vm: crate::script_calls::VmWith<()>) {
    let ids: Vec<u32> = match LANDED.lock() {
        Ok(mut l) if !l.is_empty() => std::mem::take(&mut *l),
        _ => return,
    };
    vm.run(|script| {
        let Some(script) = script else { return };
        for id in &ids {
            script.fire_event("QUEST_DATA_LOAD_RESULT", vec![V::Int(i64::from(*id)), V::Bool(true)]);
        }
    });
}
