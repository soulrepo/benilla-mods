//! nampower's app half: the Spell.dbc rows its readers answer from.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::nampower::spell::{set_spells, SpellRec};

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.add_systems(Update, (seat_spell_table, aura_events, player_state, publish_items, publish_mods, publish_units, mirror_cvars));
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
    }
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

fn guid_str(g: u64) -> benilla_ui::script::ScriptValue {
    benilla_ui::script::ScriptValue::Str(format!("0x{g:016X}"))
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
        E::SpellGo { caster, spell_id, cast_flags, hits, misses, target, go_target, .. } => (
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
        ),
        E::SpellFailedOther { caster, spell_id } => {
            ("SPELL_FAILED_OTHER".into(), vec![guid_str(caster), int(spell_id)])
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
                        icons.insert(*id, format!("Interface\\Icons\\{name}"));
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
        if let Some((rows, _)) = wdbc(&bytes) {
            for r in rows {
                if let (Some(id), Some(icon)) = (r.first(), r.get(117)) {
                    ids.insert(*id, *icon);
                }
            }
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
    units: Query<(Entity, &crate::net::Guid, Ref<crate::net::ObjectStore>)>,
    mut removed: RemovedComponents<crate::net::ObjectStore>,
    mut by_entity: Local<HashMap<Entity, u64>>,
) {
    use benilla_ui::script::octo_mods::nampower::unitdata::UNITS;
    let Ok(mut map) = UNITS.write() else { return };
    let map = map.get_or_insert_with(HashMap::new);
    for e in removed.read() {
        if let Some(g) = by_entity.remove(&e) {
            map.remove(&g);
        }
    }
    for (entity, guid, store) in &units {
        if !store.is_unit() || !(store.is_changed() || !map.contains_key(&guid.0)) {
            continue;
        }
        let mut words = vec![0u32; 0xBC];
        for (i, v) in store.0.raw_fields() {
            if let Some(w) = words.get_mut(usize::from(i)) {
                *w = v;
            }
        }
        map.insert(guid.0, words);
        by_entity.insert(entity, guid.0);
    }
}

/// `GetItemStats`' records: every template the client holds, re-published when one lands.
fn publish_items(items: Res<crate::items::Items>, mut seen: Local<Option<u64>>) {
    use benilla_ui::script::octo_mods::nampower::data::{Field, ITEMS};
    let count = items.change_count();
    if *seen == Some(count) {
        return;
    }
    *seen = Some(count);
    let mut out = HashMap::new();
    for entry in items.cached_template_ids() {
        let Some(t) = items.template(entry, 0, crate::query_cache::Ask::Read) else { continue };
        let i = |v: i64| Field::Int(v);
        let arr = |v: Vec<f64>| Field::Arr(v);
        let mut m: HashMap<&'static str, Field> = HashMap::new();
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
        m.insert("bonusStat", arr(t.stats.iter().map(|s| f64::from(s.0)).collect()));
        m.insert("bonusAmount", arr(t.stats.iter().map(|s| f64::from(s.1)).collect()));
        m.insert("minDamage", arr(t.damages.iter().map(|d| f64::from(d.min)).collect()));
        m.insert("maxDamage", arr(t.damages.iter().map(|d| f64::from(d.max)).collect()));
        m.insert("damageType", arr(t.damages.iter().map(|d| f64::from(d.school)).collect()));
        let mut res = vec![f64::from(t.armor)];
        res.extend(t.resistances.iter().map(|r| f64::from(*r)));
        m.insert("resistances", arr(res));
        m.insert("delay", i(t.delay_ms.into()));
        m.insert("ammoType", i(t.ammo_type.into()));
        m.insert("rangedModRange", Field::Num(f64::from(t.ranged_mod_range)));
        m.insert("spellID", arr(t.spells.iter().map(|s| f64::from(s.spell_id)).collect()));
        m.insert("spellTrigger", arr(t.spells.iter().map(|s| f64::from(s.trigger)).collect()));
        m.insert("spellCharges", arr(t.spells.iter().map(|s| f64::from(s.charges)).collect()));
        m.insert("spellCooldown", arr(t.spells.iter().map(|s| f64::from(s.cooldown_ms)).collect()));
        m.insert("spellCategory", arr(t.spells.iter().map(|s| f64::from(s.category)).collect()));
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
        m.insert("bagFamily", i(t.bag_family.into()));
        out.insert(entry, m);
    }
    if let Ok(mut w) = ITEMS.write() {
        *w = Some(out);
    }
}

/// `GetSpellModifiers`' tables and `GetSpellPower`'s fields, when they change.
fn publish_mods(
    mods: Option<Res<crate::spell::SpellModifiers>>,
    me: Query<&crate::net::ObjectStore, With<crate::net::SelfPlayer>>,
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
    let benilla_protocol::SessionEvent::SpellGo { caster, spell_id, hits, .. } = ev else {
        return;
    };
    let Some(spells) = spells else { return };
    let Some(d) = spells.catalog.get(spell_id) else { return };
    let me = me.0.unwrap_or(0);
    let duration = spells.durations.get(d.duration_index).map_or(0, |r| r.base_ms.max(0));
    let targets: Vec<u64> = if hits.is_empty() { vec![caster] } else { hits };
    let mut out = Vec::new();
    for (i, &effect) in d.effects.iter().enumerate() {
        if effect != 6 && effect != 35 {
            continue;
        }
        for &t in &targets {
            let name = if t == me { "AURA_CAST_ON_SELF" } else { "AURA_CAST_ON_OTHER" };
            out.push((
                name,
                vec![
                    int(spell_id),
                    guid_str(caster),
                    guid_str(t),
                    int(effect),
                    int(d.effect_apply_aura[i]),
                    int(d.effect_amplitude[i]),
                    int(d.effect_misc_value[i]),
                    int(duration),
                    int(0),
                ],
            ));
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
