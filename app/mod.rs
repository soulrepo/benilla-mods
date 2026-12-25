//! nampower's app half: the Spell.dbc rows its readers answer from.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::nampower::spell::{set_spells, SpellRec};

mod cast_events;
mod tooltip;
mod queue;
mod events;
mod pet;

pub(crate) fn build(app: &mut App) {
    events::build(app);
    cast_events::build(app);
    queue::build(app);
    tooltip::build();
    pet::build(app);
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.add_systems(Update, (seat_spell_table, aura_events, player_state, publish_items, publish_mods, publish_units, mirror_cvars, publish_history, publish_inventory));
    app.net_handler(K::SpellStart, spell_events)
        .net_handler(K::SpellGo, spell_events)
        .net_handler(K::SpellFailedOther, spell_events)
        .net_handler(K::SpellDelayed, spell_events)
        .net_handler(K::SpellGo, aura_cast_events)
        .net_handler(K::QuestDetail, quest_dialog)
        .net_handler(K::QuestProgress, quest_dialog)
        .net_handler(K::QuestOffer, quest_dialog)
        .net_handler(K::QuestComplete, quest_dialog)
        .net_handler(K::QuestGreeting, quest_dialog);
    if let Some(home) = crate::local_state::home() {
        benilla_ui::script::octo_mods::nampower::files::set_custom_dir(home.join("CustomData"));
        benilla_ui::script::octo_mods::nampower::files::set_imports_dir(home.join("Imports"));
    }
    if let Ok(mut h) = crate::ui_unit::field_events::OCTO_UNIT_SIGNAL.write() {
        *h = Some(unit_signal);
    }
    if let Ok(mut h) = crate::ui_unit::OCTO_UNIT_COMBAT.write() {
        *h = Some(unit_combat);
    }
}

/// `NP_EnableUnitEventsGuid` and `NP_EnableUnitEventsGuidFiltering` (both 1 unless set).
static UNIT_GUID_EVENTS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0b11);

/// nampower's `TriggerUnitEvents` (`unit.cpp`) after the client's token fan-out: the event with
/// the unit's guid as its argument (high-frequency ids filtered while filtering is on), then the
/// curated `*_GUID` event with the unit's token flags.
fn unit_signal(script: &mut benilla_ui::script::UiScript, guid: u64, id: u16, event: &str, tokens: &[String]) {
    use benilla_ui::script::ScriptValue as V;
    if guid == 0 {
        return;
    }
    let guid_str = guid_hex(guid);
    let flags = UNIT_GUID_EVENTS.load(std::sync::atomic::Ordering::Relaxed);
    if flags & 1 != 0 {
        let filtered = flags & 2 != 0 && (id < 182 || matches!(id, 183 | 184 | 186 | 345));
        if !filtered {
            script.fire_event(event, vec![V::Str(guid_str.clone())]);
        }
    }
    let guid_event = match event {
        "UNIT_PET" => "UNIT_PET_GUID",
        "UNIT_HEALTH" => "UNIT_HEALTH_GUID",
        "UNIT_MANA" => "UNIT_MANA_GUID",
        "UNIT_RAGE" => "UNIT_RAGE_GUID",
        "UNIT_ENERGY" => "UNIT_ENERGY_GUID",
        "UNIT_FLAGS" => "UNIT_FLAGS_GUID",
        "UNIT_AURA" => "UNIT_AURA_GUID",
        "UNIT_DYNAMIC_FLAGS" => "UNIT_DYNAMIC_FLAGS_GUID",
        "UNIT_NAME_UPDATE" => "UNIT_NAME_UPDATE_GUID",
        "UNIT_PORTRAIT_UPDATE" => "UNIT_PORTRAIT_UPDATE_GUID",
        "UNIT_MODEL_CHANGED" => "UNIT_MODEL_CHANGED_GUID",
        "UNIT_INVENTORY_CHANGED" => "UNIT_INVENTORY_CHANGED_GUID",
        "PLAYER_GUILD_UPDATE" => "PLAYER_GUILD_UPDATE_GUID",
        _ => return,
    };
    let has = |t: &str| tokens.iter().any(|x| x.eq_ignore_ascii_case(t));
    let index = |prefix: &str| {
        tokens
            .iter()
            .find_map(|t| {
                let rest = t.to_ascii_lowercase();
                let n = rest.strip_prefix(prefix)?;
                n.parse::<i64>().ok()
            })
            .unwrap_or(0)
    };
    let b = |v: bool| V::Int(i64::from(v));
    script.fire_event(
        guid_event,
        vec![
            V::Str(guid_str),
            b(has("player")),
            b(has("target")),
            b(has("mouseover")),
            b(has("pet")),
            V::Int(index("party")),
            V::Int(index("raid")),
        ],
    );
}

/// `GetQuestDialogQuestId`: the quest of the detail, progress or reward panel; the greeting and
/// the turn-in's completion leave no quest dialog.
fn quest_dialog(In(ev): In<benilla_protocol::SessionEvent>) {
    use benilla_protocol::SessionEvent as E;
    let id = match &ev {
        E::QuestDetail(d) => d.quest_id,
        E::QuestProgress(p) => p.quest_id,
        E::QuestOffer(o) => o.quest_id,
        _ => 0,
    };
    benilla_ui::script::octo_mods::nampower::files::QUEST_DIALOG_ID.store(id, std::sync::atomic::Ordering::Relaxed);
}

/// The scripts' player state and their aura cancels (`ui/scripts.rs`).
fn player_state(
    player: Option<Res<crate::player::Player>>,
    commands: Option<Res<crate::net::NetCommands>>,
) {
    use benilla_ui::script::octo_mods::nampower::scripts::{CANCELS, MOVE_FLAGS};
    MOVE_FLAGS.store(
        player.as_deref().map_or(0, |p| p.move_flags()),
        std::sync::atomic::Ordering::Relaxed,
    );
    let ids = CANCELS.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default();
    if let Some(commands) = commands {
        for spell_id in ids {
            let _ = commands.0.send(crate::net::ClientCommand::CancelAura { spell_id });
        }
    }
}

/// `0x` and the guid's 16 upper-case hex digits.
fn guid_hex(guid: u64) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(18);
    out.push_str("0x");
    out.extend((0..16).map(|i| char::from(HEX[(guid >> (60 - i * 4)) as usize & 0xF])));
    out
}

fn guid_str(g: u64) -> benilla_ui::script::ScriptValue {
    benilla_ui::script::ScriptValue::Str(guid_hex(g))
}

fn int(v: impl Into<i64>) -> benilla_ui::script::ScriptValue {
    benilla_ui::script::ScriptValue::Int(v.into())
}

/// nampower's SPELL_START_*, SPELL_GO_*, SPELL_FAILED_OTHER and SPELL_DELAYED_* (EVENTS.md),
/// from the packets benilla already decodes. The item id is not known here (0).
fn spell_events(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let me = me.0.unwrap_or(0);
    let side = |caster: u64| if caster == me { "SELF" } else { "OTHER" };
    let (name, args) = match ev {
        E::SpellStart { caster, spell_id, cast_flags, cast_time_ms, target, .. } => (
            format!("SPELL_START_{}", side(caster)),
            vec![
                int(0),
                int(spell_id),
                guid_str(caster),
                guid_str(target.unwrap_or(0)),
                int(cast_flags),
                int(cast_time_ms),
                int(0),
                int(0),
            ],
        ),
        E::SpellGo { caster, spell_id, cast_flags, hits, misses, target, go_target, .. } => {
            if caster == me {
                queue::own_spell_go(spell_id);
            }
            (
            format!("SPELL_GO_{}", side(caster)),
            vec![
                int(0),
                int(spell_id),
                guid_str(caster),
                guid_str(target.or(go_target).unwrap_or(0)),
                int(cast_flags),
                int(hits.len() as i64),
                int(misses.len() as i64),
            ],
        )
        }
        E::SpellFailedOther { caster, spell_id } => {
            ("SPELL_FAILED_OTHER".into(), vec![guid_str(caster), int(spell_id)])
        }
        E::SpellDelayed { caster, delay_ms } if caster == me => {
            queue::delayed(delay_ms);
            (format!("SPELL_DELAYED_{}", side(caster)), vec![guid_str(caster), int(delay_ms)])
        }
        E::SpellDelayed { caster, delay_ms } => (
            format!("SPELL_DELAYED_{}", side(caster)),
            vec![guid_str(caster), int(delay_ms)],
        ),
        _ => return,
    };
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event(&name, args);
        }
    });
}

/// nampower's eight buff/debuff events (EVENTS.md "Buff/Debuff Events"): each unit's 48 aura
/// slots compared with what they held last frame. Args: guid, luaSlot, spellId, stackCount,
/// auraLevel, auraSlot, state (0 added, 1 removed, 2 stack change).
fn aura_events(
    units: Query<(&crate::net::Guid, &crate::net::ObjectStore), Changed<crate::net::ObjectStore>>,
    me: Res<crate::net::SelfGuid>,
    mut seen: Local<std::collections::HashMap<u64, [(u32, u8, u8); 48]>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let me = me.0.unwrap_or(0);
    let mut out: Vec<(String, Vec<benilla_ui::script::ScriptValue>)> = Vec::new();
    for (guid, store) in &units {
        let mut now = [(0u32, 0u8, 0u8); 48];
        for a in store.0.unit_auras() {
            now[a.slot as usize] = (a.spell_id, a.stacks, a.level);
        }
        let Some(was) = seen.insert(guid.0, now) else {
            continue; // first sight: its auras are the unit's, not new
        };
        if was == now {
            continue;
        }
        // Lua slot: the 1-based index among the live auras of that half, as UnitBuff counts.
        let lua_slot = |slots: &[(u32, u8, u8); 48], slot: usize| -> i64 {
            let range = if slot < 32 { 0..32 } else { 32..48 };
            if slots[slot].0 == 0 {
                return 0;
            }
            range.filter(|&i| i <= slot && slots[i].0 != 0).count() as i64
        };
        let who = if guid.0 == me { "SELF" } else { "OTHER" };
        for slot in 0..48 {
            let (old, new) = (was[slot], now[slot]);
            if old == new {
                continue;
            }
            let kind = if slot < 32 { "BUFF" } else { "DEBUFF" };
            let mut push = |verb: &str, a: (u32, u8, u8), from: &[(u32, u8, u8); 48], state: i64| {
                out.push((
                    format!("{kind}_{verb}_{who}"),
                    vec![
                        guid_str(guid.0),
                        int(lua_slot(from, slot)),
                        int(a.0),
                        int(a.1),
                        int(a.2),
                        int(slot as i64),
                        int(state),
                    ],
                ));
            };
            if old.0 != 0 && old.0 != new.0 {
                push("REMOVED", old, &was, 1);
            }
            if new.0 != 0 && old.0 != new.0 {
                push("ADDED", new, &now, 0);
            } else if new.0 != 0 && old.0 == new.0 && old.1 != new.1 {
                push(if new.1 > old.1 { "ADDED" } else { "REMOVED" }, new, &now, 2);
            }
        }
    }
    if out.is_empty() {
        return;
    }
    vm.run(|script| {
        if let Some(script) = script {
            for (name, args) in out {
                script.fire_event(&name, args);
            }
        }
    });
}

/// A WDBC file's rows: `(fields, strings)` per record, u32 fields.
fn wdbc(bytes: &[u8]) -> Option<(Vec<Vec<u32>>, &[u8])> {
    let u = |o: usize| bytes.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if bytes.get(0..4)? != b"WDBC" {
        return None;
    }
    let (n, fields, size, strings) = (u(4)? as usize, u(8)? as usize, u(12)? as usize, u(16)? as usize);
    let base = 20;
    let mut rows = Vec::with_capacity(n);
    for r in 0..n {
        let at = base + r * size;
        rows.push((0..fields).map(|f| u(at + f * 4).unwrap_or(0)).collect());
    }
    let strs = bytes.get(base + n * size..base + n * size + strings)?;
    Some((rows, strs))
}

fn cstr(strs: &[u8], at: u32) -> String {
    let at = at as usize;
    let end = strs[at.min(strs.len())..].iter().position(|b| *b == 0).map_or(strs.len(), |e| at + e);
    String::from_utf8_lossy(&strs[at.min(strs.len())..end]).into_owned()
}

/// `ItemDisplayInfo.dbc`'s inventory icons (column 5) and `SpellRange.dbc`'s rows (min, max,
/// flags, the enUS name at column 4).
fn seat_dbc_tables(assets: Option<&benilla_assets::WorldAssets>) {
    use benilla_assets::LockRecover as _;
    use benilla_ui::script::octo_mods::nampower::data::{DISPLAY_ICONS, RANGES};
    let Some(assets) = assets else { return };
    let mut chain = assets.chain.lock_recover();
    let mut icons = HashMap::new();
    if let Ok(bytes) = chain.read_file("DBFilesClient\\ItemDisplayInfo.dbc") {
        if let Some((rows, strs)) = wdbc(&bytes) {
            for r in rows {
                if let (Some(id), Some(at)) = (r.first(), r.get(5)) {
                    let name = cstr(strs, *at);
                    if !name.is_empty() {
                        icons.insert(*id, name);
                    }
                }
            }
        }
    }
    let _ = DISPLAY_ICONS.set(icons);
    let mut ranges = HashMap::new();
    if let Ok(bytes) = chain.read_file("DBFilesClient\\SpellRange.dbc") {
        if let Some((rows, strs)) = wdbc(&bytes) {
            for r in rows {
                if r.len() > 4 {
                    ranges.insert(
                        r[0],
                        (f32::from_bits(r[1]), f32::from_bits(r[2]), r[3], cstr(strs, r[4])),
                    );
                }
            }
        }
    }
    let _ = RANGES.set(ranges);
}

/// `Spell.dbc`'s `SpellIconID` (column 117) per spell, and `SpellIcon.dbc`'s paths.
fn icon_tables(
    assets: Option<&benilla_assets::WorldAssets>,
) -> (HashMap<u32, u32>, HashMap<u32, String>) {
    use benilla_assets::LockRecover as _;
    let (mut ids, mut paths) = (HashMap::new(), HashMap::new());
    let Some(assets) = assets else { return (ids, paths) };
    let mut chain = assets.chain.lock_recover();
    if let Ok(bytes) = chain.read_file("DBFilesClient\\Spell.dbc") {
        if let Some((rows, strs)) = wdbc(&bytes) {
            let mut raw = HashMap::with_capacity(rows.len());
            for r in rows {
                if let (Some(id), Some(icon)) = (r.first(), r.get(117)) {
                    ids.insert(*id, *icon);
                }
                if let Some(id) = r.first().copied() {
                    raw.insert(id, r.into_boxed_slice());
                }
            }
            benilla_ui::script::octo_mods::nampower::spell::set_spell_raw(raw, strs.to_vec());
        }
    }
    if let Ok(bytes) = chain.read_file("DBFilesClient\\SpellIcon.dbc") {
        if let Some((rows, strs)) = wdbc(&bytes) {
            for r in rows {
                if let (Some(id), Some(at)) = (r.first(), r.get(1)) {
                    paths.insert(*id, cstr(strs, *at));
                }
            }
        }
    }
    (ids, paths)
}

/// `GetUnitData`'s descriptors: each unit's, written when it changes, dropped when it goes.
fn publish_units(
    units: Query<(Entity, &crate::net::Guid, &crate::net::ObjectStore), Changed<crate::net::ObjectStore>>,
    mut removed: RemovedComponents<crate::net::ObjectStore>,
    mut by_entity: Local<HashMap<Entity, u64>>,
) {
    use benilla_ui::script::octo_mods::nampower::unitdata::UNITS;
    let removed_any = !removed.is_empty();
    if !removed_any && units.is_empty() {
        return;
    }
    let Ok(mut map) = UNITS.write() else { return };
    let map = map.get_or_insert_with(HashMap::new);
    for e in removed.read() {
        if let Some(g) = by_entity.remove(&e) {
            map.remove(&g);
        }
    }
    for (entity, guid, store) in &units {
        if !store.is_unit() {
            continue;
        }
        let words = map.entry(guid.0).or_insert_with(|| vec![0u32; 0xBC]);
        words.fill(0);
        for (i, v) in store.0.raw_fields() {
            if let Some(w) = words.get_mut(usize::from(i)) {
                *w = v;
            }
        }
        by_entity.insert(entity, guid.0);
    }
}

/// `GetItemStats`' records: every template the client holds, inserted incrementally when new ones land.
fn publish_items(items: Res<crate::items::Items>, mut seen: Local<Option<u64>>) {
    use benilla_ui::script::octo_mods::nampower::data::{Field, ITEMS};
    let count = items.change_count();
    if *seen == Some(count) {
        return;
    }
    *seen = Some(count);
    let Ok(mut w) = ITEMS.write() else { return };
    let out = w.get_or_insert_with(HashMap::new);
    for entry in items.cached_template_ids() {
        if out.contains_key(&entry) {
            continue;
        }
        let Some(t) = items.template(entry, 0, crate::query_cache::Ask::Read) else { continue };
        let i = |v: i64| Field::Int(v);
        let arr = |v: Vec<f64>| Field::Arr(v);
        let mut m: HashMap<&'static str, Field> = HashMap::with_capacity(50);
        m.insert("displayName", Field::Str(t.name.clone()));
        m.insert("description", Field::Str(t.description.clone()));
        m.insert("class", i(t.class.into()));
        m.insert("subclass", i(t.subclass.into()));
        m.insert("displayInfoID", i(t.display_info_id.into()));
        m.insert("quality", i(t.quality.into()));
        m.insert("flags", i(t.flags.into()));
        m.insert("buyPrice", i(t.buy_price.into()));
        m.insert("sellPrice", i(t.sell_price.into()));
        m.insert("inventoryType", i(t.inventory_type.into()));
        m.insert("allowableClass", i(t.allowable_class.into()));
        m.insert("allowableRace", i(t.allowable_race.into()));
        m.insert("itemLevel", i(t.item_level.into()));
        m.insert("requiredLevel", i(t.required_level.into()));
        m.insert("requiredSkill", i(t.required_skill.into()));
        m.insert("requiredSkillRank", i(t.required_skill_rank.into()));
        m.insert("requiredSpell", i(t.required_spell.into()));
        m.insert("requiredHonorRank", i(t.required_honor_rank.into()));
        m.insert("requiredCityRank", i(t.required_city_rank.into()));
        m.insert("requiredRep", i(t.required_rep_faction.into()));
        m.insert("requiredRepRank", i(t.required_rep_rank.into()));
        m.insert("maxCount", i(t.max_count.into()));
        m.insert("stackable", i(t.stackable.into()));
        m.insert("containerSlots", i(t.container_slots.into()));
        // The fixed-width blocks as the client caches them: ten stats, five damages, seven
        // resistances, five spells (an empty spell block is 0,0,0,-1,0,-1 on the wire).
        let mut stat = [(0u32, 0i32); 10];
        for (k, s) in t.stats.iter().take(10).enumerate() {
            stat[k] = *s;
        }
        m.insert("bonusStat", arr(stat.iter().map(|s| f64::from(s.0)).collect()));
        m.insert("bonusAmount", arr(stat.iter().map(|s| f64::from(s.1)).collect()));
        let mut dmg = [(0f32, 0f32, 0u32); 5];
        for (k, d) in t.damages.iter().take(5).enumerate() {
            dmg[k] = (d.min, d.max, d.school);
        }
        m.insert("minDamage", arr(dmg.iter().map(|d| f64::from(d.0)).collect()));
        m.insert("maxDamage", arr(dmg.iter().map(|d| f64::from(d.1)).collect()));
        m.insert("damageType", arr(dmg.iter().map(|d| f64::from(d.2)).collect()));
        let mut res = vec![f64::from(t.armor)];
        res.extend(t.resistances.iter().map(|r| f64::from(*r)));
        m.insert("resistances", arr(res));
        m.insert("delay", i(t.delay_ms.into()));
        m.insert("ammoType", i(t.ammo_type.into()));
        m.insert("rangedModRange", i(t.ranged_mod_range as i64));
        let mut sp = [(0u32, 0u32, 0i32, -1i32, 0u32, -1i32); 5];
        for e in &t.spells {
            if let Some(slot) = sp.get_mut(usize::from(e.index)) {
                *slot = (e.spell_id, e.trigger, e.charges, e.cooldown_ms, e.category, e.category_cooldown_ms);
            }
        }
        m.insert("spellID", arr(sp.iter().map(|s| f64::from(s.0)).collect()));
        m.insert("spellTrigger", arr(sp.iter().map(|s| f64::from(s.1)).collect()));
        m.insert("spellCharges", arr(sp.iter().map(|s| f64::from(s.2)).collect()));
        m.insert("spellCooldown", arr(sp.iter().map(|s| f64::from(s.3)).collect()));
        m.insert("spellCategory", arr(sp.iter().map(|s| f64::from(s.4)).collect()));
        m.insert("spellCategoryCooldown", arr(sp.iter().map(|s| f64::from(s.5)).collect()));
        m.insert("bonding", i(t.bonding.into()));
        m.insert("pageText", i(t.page_text.into()));
        m.insert("languageID", i(t.language_id.into()));
        m.insert("pageMaterial", i(t.page_material.into()));
        m.insert("startQuestID", i(t.start_quest.into()));
        m.insert("lockID", i(t.lock_id.into()));
        m.insert("material", i(t.material.into()));
        m.insert("sheatheType", i(t.sheath.into()));
        m.insert("randomProperty", i(t.random_property.into()));
        m.insert("block", i(t.block.into()));
        m.insert("itemSet", i(t.item_set.into()));
        m.insert("maxDurability", i(t.max_durability.into()));
        m.insert("area", i(t.area.into()));
        m.insert("map", i(t.map.into()));
        // The installed DLL's ItemStats_C reads its item id where bagFamily sits, and its
        // duration as 0; this answers as it does.
        m.insert("bagFamily", i(entry.into()));
        m.insert("duration", i(0));
        out.insert(entry, m);
    }
}

/// `GetSpellModifiers`' tables and `GetSpellPower`'s fields, when they change.
fn publish_mods(
    mods: Option<Res<crate::spell::SpellModifiers>>,
    me: Query<&crate::net::ObjectStore, (With<crate::net::SelfPlayer>, Changed<crate::net::ObjectStore>)>,
) {
    use benilla_ui::script::octo_mods::nampower::data::{MODS, SPELL_POWER};
    if let Some(mods) = mods.filter(|m| m.is_changed()) {
        let (flat, pct, family, ops) = mods.octo_tables();
        if let Ok(mut m) = MODS.lock() {
            *m = Some((flat.to_vec(), pct.to_vec(), family, ops));
        }
    }
    if let Ok(store) = me.single() {
        let f = &store.0;
        let mut pos = [0i64; 7];
        let mut neg = [0i64; 7];
        for s in 0..7u8 {
            pos[usize::from(s)] = i64::from(f.player_mod_damage_done_pos(s).unwrap_or(0));
            neg[usize::from(s)] = i64::from(f.player_mod_damage_done_neg(s).unwrap_or(0));
        }
        if let Ok(mut p) = SPELL_POWER.lock() {
            *p = Some((pos, neg));
        }
    }
}

fn seat_spell_table(
    spells: Option<Res<crate::ui_action::Spells>>,
    assets: Option<Res<benilla_assets::WorldAssets>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let Some(spells) = spells else { return };
    let (icon_ids, icon_paths) = icon_tables(assets.as_deref());
    seat_dbc_tables(assets.as_deref());
    benilla_ui::script::octo_mods::nampower::spell::set_icon_paths(icon_paths);
    let rows: HashMap<u32, SpellRec> = spells
        .catalog
        .iter()
        .map(|(id, d)| {
            let rec = SpellRec {
                name: d.name.clone(),
                rank: d.rank.clone().unwrap_or_default(),
                school: d.school,
                mechanic: d.mechanic,
                attributes: d.attributes,
                attributes_ex: d.attributes_ex,
                attributes_ex3: d.attributes_ex3,
                power_type: d.power_type,
                mana_cost: d.mana_cost,
                range_index: d.range_index,
                casting_time_index: d.casting_time_index,
                duration_index: d.duration_index,
                stack_amount: d.stack_amount,
                spell_family: d.spell_family,
                spell_family_flags: d.spell_family_flags,
                recovery_ms: d.recovery_ms,
                category_recovery_ms: d.category_recovery_ms,
                duration_ms: spells.durations.get(d.duration_index).map_or(0, |r| r.base_ms),
                icon: d.icon.clone(),
                icon_id: icon_ids.get(&id).copied().unwrap_or(0),
                effect_apply_aura: d.effect_apply_aura,
                effect_implicit_target_a: d.effect_implicit_target_a,
                range: spells.ranges.get(d.range_index).map_or((0.0, 0.0), |r| (r.min, r.max)),
            };
            (id, rec)
        })
        .collect();
    set_spells(rows);
    *done = true;
}

/// nampower's AURA_CAST_ON_SELF / AURA_CAST_ON_OTHER (EVENTS.md): one per aura-applying effect
/// (APPLY_AURA 6, APPLY_AREA_AURA 35) per unit the spell hit, or the caster when it hit none.
/// Args: spellId, casterGuid, targetGuid, effect, effectAuraName, effectAmplitude,
/// effectMiscValue, durationMs (the base, without the caster's modifiers), auraCapStatus (0).
fn aura_cast_events(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_ui::script::octo_mods::nampower::spell::raw_cols;
    let benilla_protocol::SessionEvent::SpellGo { caster, spell_id, hits, .. } = ev else {
        return;
    };
    let effects = raw_cols(spell_id, 61, 3);
    if effects.len() != 3 {
        return;
    }
    // doesSpellApplyAura: an aura-applying effect (6, 35, 119, 128, 129, 132).
    let applies = |e: u32| matches!(e, 6 | 35 | 119 | 128 | 129 | 132);
    if !effects.iter().any(|e| applies(*e)) {
        return;
    }
    let (ta, tb) = (raw_cols(spell_id, 82, 3), raw_cols(spell_id, 85, 3));
    let (aura, amp, misc) = (raw_cols(spell_id, 91, 3), raw_cols(spell_id, 94, 3), raw_cols(spell_id, 106, 3));
    let me = me.0.unwrap_or(0);
    let own = caster == me;
    // GetSpellDuration(spell, ignoreModifiers = not the player's cast).
    let base = spells
        .as_deref()
        .and_then(|s| s.catalog.get(spell_id).map(|d| s.durations.get(d.duration_index).map_or(0, |r| r.base_ms.max(0))))
        .unwrap_or(0);
    let duration = if own {
        benilla_ui::script::octo_mods::nampower::data::apply_mod(spell_id, 1, f64::from(base)) as i64
    } else {
        i64::from(base)
    }
    .max(0);
    let cap_status = |guid: u64| -> i64 {
        let units = benilla_ui::script::octo_mods::nampower::unitdata::UNITS.read();
        let Some(words) = units.ok().and_then(|u| u.as_ref().and_then(|m| m.get(&guid).cloned())) else { return 0 };
        let slots = &words[0x2F..0x2F + 48];
        let buffs = slots[..32].iter().filter(|s| **s != 0).count();
        let debuffs = slots[32..].iter().filter(|s| **s != 0).count();
        i64::from(buffs >= 32) | (i64::from(debuffs >= 16) << 1)
    };
    let mut out = Vec::new();
    let mut push = |i: usize, target: u64, as_caster: bool| {
        let name = if target == me { "AURA_CAST_ON_SELF" } else { "AURA_CAST_ON_OTHER" };
        let tstr = if as_caster || target != 0 { guid_str(target) } else { benilla_ui::script::ScriptValue::Nil };
        out.push((
            name,
            vec![
                int(spell_id),
                guid_str(caster),
                tstr,
                int(effects[i]),
                int(aura[i]),
                int(amp[i]),
                int(misc[i] as i32),
                int(duration),
                int(if target != 0 { cap_status(target) } else { 0 }),
            ],
        ));
    };
    const AOE: [u32; 6] = [15, 16, 24, 28, 36, 54];
    for i in 0..3 {
        if !applies(effects[i]) {
            continue;
        }
        let (a, b) = (ta[i], tb[i]);
        if a == 1 {
            push(i, caster, true);
            continue;
        }
        if hits.is_empty() || a == 0 {
            push(i, 0, false);
        } else if (2..=6).contains(&a) || (11..=14).contains(&a) || a == 21 || a == 25 || a == 27 {
            push(i, hits[0], false);
        } else if AOE.contains(&a) || AOE.contains(&b) {
            for &t in hits.iter().filter(|t| **t != caster) {
                push(i, t, false);
            }
        } else {
            for &t in &hits {
                push(i, t, false);
            }
        }
    }
    if out.is_empty() {
        return;
    }
    vm.run(|script| {
        if let Some(script) = script {
            for (name, args) in out {
                script.fire_event(name, args);
            }
        }
    });
}

/// nampower's live settings (its `updateFromCvar`), each applied when its own value changes, onto
/// the reference constants it writes, which SuperWoW writes too (last write wins):
/// - `NP_NameplateDistance`: the nameplate reach in yards (`crate::vplates::OCTO_PLATE_RANGE`);
///   0, its default here, leaves the game's own.
/// - `NP_ChatBubbleDistance`: the chat-bubble reach (`crate::chat_bubble::OCTO_BUBBLE_RANGE`).
/// - `NP_ChatBubblesWhisper` / `Raid` / `Battleground`: those kinds bubble
///   (`crate::chat_bubble::OCTO_BUBBLES[1]`).
fn mirror_cvars(cvars: Option<Res<crate::cvars::Cvars>>, mut seen: Local<HashMap<&'static str, String>>) {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(cvars) = cvars else { return };
    if !cvars.is_changed() {
        return;
    }
    let mut changed = |name: &'static str| -> Option<f32> {
        let v = cvars.get(name)?;
        if seen.get(name).is_some_and(|s| s == v) {
            return None;
        }
        seen.insert(name, v.to_string());
        Some(crate::cvars::record_float(v))
    };
    if let Some(d) = changed("NP_NameplateDistance").filter(|d| *d > 0.0) {
        crate::vplates::OCTO_PLATE_RANGE.store(d.to_bits(), Relaxed);
    }
    if let Some(d) = changed("NP_ChatBubbleDistance").filter(|d| *d > 0.0) {
        crate::chat_bubble::OCTO_BUBBLE_RANGE.store(d.trunc().to_bits(), Relaxed);
    }
    {
        let mut any = false;
        for name in ["NP_QueueCastTimeSpells", "NP_QueueInstantSpells", "NP_QueueChannelingSpells",
            "NP_SpellQueueWindowMs", "NP_ChannelQueueWindowMs", "NP_NonGcdBufferTimeMs", "NP_MinBufferTimeMs",
            "NP_MaxBufferIncreaseMs", "NP_QueueSpellsOnCooldown", "NP_CooldownQueueWindowMs", "NP_RetryServerRejectedSpells",
            "NP_SpamProtectionEnabled", "NP_PreventMountingWhenBuffCapped", "NP_QueueOnSwingSpells",
            "NP_OnSwingBufferCooldownMs", "NP_QueueTargetingSpells", "NP_TargetingQueueWindowMs",
            "NP_QuickcastTargetingSpells", "NP_QuickcastOnDoubleCast", "NP_ChannelLatencyReductionPercentage",
            "NP_DoubleCastToEndChannelEarly", "NP_InterruptChannelsOutsideQueueWindow",
            "NP_ReplaceMatchingNonGcdCategory", "NP_OptimizeBufferUsingPacketTimings"] {
            any |= changed(name).is_some();
        }
        if any {
            let on = |name| cvars.flag(name).unwrap_or(true);
            let ms = |name, d: u64| cvars.get(name).and_then(|v| v.trim().parse::<f64>().ok()).map_or(d, |v| v.max(0.0) as u64);
            if let Ok(mut st) = queue::SETTINGS.lock() {
                *st = queue::Settings {
                    queue_cast_time: on("NP_QueueCastTimeSpells"),
                    queue_instant: on("NP_QueueInstantSpells"),
                    queue_channeling: on("NP_QueueChannelingSpells"),
                    spell_window_ms: ms("NP_SpellQueueWindowMs", 500),
                    channel_window_ms: ms("NP_ChannelQueueWindowMs", 1500),
                    non_gcd_buffer_ms: ms("NP_NonGcdBufferTimeMs", 100),
                    buffer_ms: ms("NP_MinBufferTimeMs", 55),
                    max_buffer_increase_ms: ms("NP_MaxBufferIncreaseMs", 30),
                    queue_on_cooldown: on("NP_QueueSpellsOnCooldown"),
                    cooldown_window_ms: ms("NP_CooldownQueueWindowMs", 250),
                    retry_rejected: on("NP_RetryServerRejectedSpells"),
                    spam_protection: on("NP_SpamProtectionEnabled"),
                    prevent_mount_capped: on("NP_PreventMountingWhenBuffCapped"),
                    queue_on_swing: cvars.flag("NP_QueueOnSwingSpells").unwrap_or(false),
                    on_swing_buffer_ms: ms("NP_OnSwingBufferCooldownMs", 500),
                    queue_targeting: on("NP_QueueTargetingSpells"),
                    targeting_window_ms: ms("NP_TargetingQueueWindowMs", 500),
                    quickcast_targeting: cvars.flag("NP_QuickcastTargetingSpells").unwrap_or(false),
                    quickcast_on_double_cast: cvars.flag("NP_QuickcastOnDoubleCast").unwrap_or(false),
                    channel_latency_pct: ms("NP_ChannelLatencyReductionPercentage", 75),
                    double_cast_ends_channel: cvars.flag("NP_DoubleCastToEndChannelEarly").unwrap_or(false),
                    interrupt_channels_outside_window: cvars.flag("NP_InterruptChannelsOutsideQueueWindow").unwrap_or(false),
                    replace_category: cvars.flag("NP_ReplaceMatchingNonGcdCategory").unwrap_or(false),
                    packet_timings: cvars.flag("NP_OptimizeBufferUsingPacketTimings").unwrap_or(false),
                };
            }
        }
    }
    if changed("NP_EnableUnitEventsGuid").is_some() | changed("NP_EnableUnitEventsGuidFiltering").is_some() {
        let on = |name| cvars.flag(name).unwrap_or(true);
        let bits = u8::from(on("NP_EnableUnitEventsGuid")) | (u8::from(on("NP_EnableUnitEventsGuidFiltering")) << 1);
        UNIT_GUID_EVENTS.store(bits, Relaxed);
    }
    if changed("NP_PreventRightClickTargetChange").is_some() | changed("NP_PreventRightClickPvPAttack").is_some() {
        use crate::target::click as c;
        let bit = |name, bit| if cvars.flag(name).unwrap_or(false) { bit } else { 0 };
        let bits = bit("NP_PreventRightClickTargetChange", c::OCTO_REFUSE_TARGET_CHANGE)
            | bit("NP_PreventRightClickPvPAttack", c::OCTO_REFUSE_PVP);
        c::OCTO_RIGHT_CLICK_REFUSES.store(bits, Relaxed);
    }
    if changed("NP_EnableEnhancedTooltips").is_some() {
        tooltip::ENABLED.store(cvars.flag("NP_EnableEnhancedTooltips").unwrap_or(true), Relaxed);
    }
    let mut kinds = false;
    for name in ["NP_ChatBubblesWhisper", "NP_ChatBubblesRaid", "NP_ChatBubblesBattleground"] {
        kinds |= changed(name).is_some();
    }
    if kinds {
        use crate::chat_bubble as b;
        let on = |name| cvars.flag(name).unwrap_or(false);
        let mut bits = 0;
        if on("NP_ChatBubblesWhisper") { bits |= b::OCTO_BUBBLE_WHISPER; }
        if on("NP_ChatBubblesRaid") { bits |= b::OCTO_BUBBLE_RAID; }
        if on("NP_ChatBubblesBattleground") { bits |= b::OCTO_BUBBLE_BATTLEGROUND; }
        b::OCTO_BUBBLES[1].store(bits, Relaxed);
    }
}

/// The cooldown readers' `SpellHistory` (`ui/cooldown.rs`): the player's list, each start on the
/// `GetTime` clock, whenever it or the frame changes.
fn publish_history(
    cooldowns: Option<Res<crate::spell::Cooldowns>>,
    clock: Option<Res<crate::ui_script::UiClock>>,
) {
    use benilla_ui::script::octo_mods::nampower::cooldown::{Node, HISTORY};
    let (Some(cooldowns), Some(clock)) = (cooldowns, clock) else { return };
    if !cooldowns.is_changed() {
        return;
    }
    let at = |t: std::time::Instant| match t.checked_duration_since(clock.anchor) {
        Some(ahead) => clock.ui_now + ahead.as_secs_f64(),
        None => clock.ui_now - clock.anchor.duration_since(t).as_secs_f64(),
    };
    let nodes: Vec<Node> = cooldowns
        .octo_history()
        .into_iter()
        .map(|e| Node {
            spell_id: e.spell_id,
            item_id: e.item_id,
            recovery_start: at(e.recovery_start),
            recovery_ms: e.recovery_ms,
            category: e.category,
            category_start: at(e.category_start),
            category_ms: e.category_ms,
            on_hold: e.on_hold,
            gcd_category: e.gcd_category,
            gcd_ms: e.gcd_ms,
        })
        .collect();
    if let Ok(mut h) = HISTORY.lock() {
        *h = nodes;
    }
}

/// The item primitives (`ui/inventory.rs`): the player's inventory slots, its bags', the bank's
/// open state and every player's visible items. The player's half is rebuilt when the player or
/// an item object changes, a player's visible items when that player changes: in a city most
/// objects that change each frame are units, which touch neither.
fn publish_inventory(
    objects: Query<(&crate::net::Guid, Ref<crate::net::ObjectStore>)>,
    me: Res<crate::net::SelfGuid>,
    bank: Option<Res<crate::ui_bank::BankOpen>>,
    mut removed: RemovedComponents<crate::net::ObjectStore>,
    mut state: Local<benilla_ui::script::octo_mods::nampower::inventory::Inventory>,
) {
    use benilla_ui::script::octo_mods::nampower::inventory::{Inst, INVENTORY};
    let bank_open = bank.as_deref().is_some_and(|b| b.is_open());
    let any_removed = removed.read().count() > 0;
    let bank_changed = bank.as_ref().is_some_and(|b| b.is_changed()) || state.bank_open != bank_open;
    let me = me.0.unwrap_or(0);
    let mut items_changed = any_removed || bank_changed || state.player != me;
    let mut players_changed: Vec<u64> = Vec::new();
    for (guid, s) in &objects {
        if !s.is_changed() {
            continue;
        }
        let f = &s.0;
        if guid.0 == me || f.is_item() {
            items_changed = true;
        }
        if f.object_type_mask().is_some_and(|m| m & 0x10 != 0) {
            players_changed.push(guid.0);
        }
    }
    if !items_changed && players_changed.is_empty() {
        return;
    }
    let visible_of = |f: &benilla_protocol::ObjectFields| -> Vec<Option<(u32, u32, u32, u32)>> {
        (0..19u8)
            .map(|i| {
                f.player_visible_item_entry(i).map(|e| {
                    (
                        e,
                        f.player_visible_item_enchant(i, 0).unwrap_or(0),
                        f.player_visible_item_enchant(i, 1).unwrap_or(0),
                        f.player_visible_item_properties(i),
                    )
                })
            })
            .collect()
    };
    if any_removed {
        // A player gone: drop its visible items (rebuilt from the live players).
        let live: std::collections::HashSet<u64> = objects.iter().map(|(g, _)| g.0).collect();
        state.visible.retain(|g, _| live.contains(g));
    }
    if items_changed {
        let by_guid: HashMap<u64, &benilla_protocol::ObjectFields> = objects
            .iter()
            .filter(|(g, s)| g.0 == me || s.0.is_item())
            .map(|(g, s)| (g.0, &s.into_inner().0))
            .collect();
        let inst = |guid: u64| -> Option<Inst> {
            if guid == 0 {
                return None;
            }
            let f = by_guid.get(&guid).filter(|f| f.is_item())?;
            let mut i = Inst { item_id: f.object_entry().unwrap_or(0), ..Default::default() };
            for (idx, val) in f.raw_fields() {
                match idx {
                    14 => i.stack_count = val,
                    15 => i.duration = val,
                    16..=20 => i.spell_charges = i.spell_charges.max((val as i32).wrapping_abs()),
                    21 => i.flags = val,
                    22 => i.permanent_enchant_id = val,
                    25 => i.temp_enchant_id = val,
                    26 => i.temp_enchant_time_left_ms = val,
                    27 => i.temp_enchant_charges = val,
                    44 => i.random_properties_id = val,
                    46 => i.durability = val,
                    47 => i.max_durability = val,
                    _ => {}
                }
            }
            Some(i)
        };
        state.bank_open = bank_open;
        state.player = 0;
        state.slots.clear();
        state.bags.clear();
        state.ammo_id = 0;
        if let Some(p) = by_guid.get(&me).copied().filter(|_| me != 0) {
            state.player = me;
            state.ammo_id = p.player_ammo_id().unwrap_or(0);
            let mut slots = vec![None; 113];
            let mut put = |abs: usize, g: Option<u64>| {
                if let Some(slot) = slots.get_mut(abs) {
                    *slot = g.and_then(&inst);
                }
            };
            for i in 0..23u8 { put(usize::from(i), p.player_inv_slot(i)); }
            for i in 0..16u8 { put(23 + usize::from(i), p.player_pack_slot(i)); }
            for i in 0..24u8 { put(39 + usize::from(i), p.player_bank_slot(i)); }
            for i in 0..6u8 { put(63 + usize::from(i), p.player_bank_bag_slot(i)); }
            for i in 0..12u8 { put(69 + usize::from(i), p.player_buyback_slot(i)); }
            for i in 0..32u8 { put(81 + usize::from(i), p.player_keyring_slot(i)); }
            state.slots = slots;
            let bag_guids = (0..4u8)
                .map(|i| (i32::from(i) + 1, p.player_inv_slot(19 + i)))
                .chain((0..6u8).map(|i| (i32::from(i) + 5, p.player_bank_bag_slot(i))));
            for (bag, g) in bag_guids {
                let Some(c) = g.filter(|g| *g != 0).and_then(|g| by_guid.get(&g)) else { continue };
                let Some(n) = c.container_num_slots() else { continue };
                let items = (0..n.min(36) as u8).map(|k| c.container_slot(k).and_then(&inst)).collect();
                state.bags.insert(bag, items);
            }
        }
    }
    if !players_changed.is_empty() {
        let wanted: std::collections::HashSet<u64> = players_changed.into_iter().collect();
        for (g, s) in &objects {
            if wanted.contains(&g.0) {
                let v = visible_of(&s.0);
                state.visible.insert(g.0, v);
            }
        }
    }
    if let Ok(mut w) = INVENTORY.write() {
        *w = Some(state.clone());
    }
}

/// nampower's `UNIT_COMBAT_GUID` (`CGGameUI_ShowCombatFeedbackHook`): every combat feedback, by guid,
/// with the hit flags the client was handed.
fn unit_combat(script: &mut benilla_ui::script::UiScript, ev: &crate::ui_unit::UnitCombatFeedback, tokens: &[String]) {
    use benilla_ui::script::ScriptValue as V;
    if ev.guid == 0 {
        return;
    }
    let has = |t: &str| tokens.iter().any(|x| x.eq_ignore_ascii_case(t));
    let index = |prefix: &str| {
        tokens
            .iter()
            .find_map(|t| t.to_ascii_lowercase().strip_prefix(prefix)?.parse::<i64>().ok())
            .unwrap_or(0)
    };
    script.fire_event(
        "UNIT_COMBAT_GUID",
        vec![
            V::Str(format!("0x{:016X}", ev.guid)),
            V::Str(ev.action.to_string()),
            V::Int(i64::from(ev.amount)),
            V::Int(i64::from(ev.school)),
            V::Int(i64::from(ev.hit_info)),
            V::Int(i64::from(has("pet"))),
            V::Int(index("party")),
            V::Int(index("raid")),
        ],
    );
}
