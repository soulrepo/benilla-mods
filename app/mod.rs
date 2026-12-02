//! nampower's app half: the Spell.dbc rows its readers answer from.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::nampower::spell::{set_spells, SpellRec};

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.add_systems(Update, (seat_spell_table, aura_events, player_state));
    app.net_handler(K::SpellStart, spell_events)
        .net_handler(K::SpellGo, spell_events)
        .net_handler(K::SpellFailedOther, spell_events)
        .net_handler(K::SpellDelayed, spell_events)
        .net_handler(K::SpellGo, aura_cast_events);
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
