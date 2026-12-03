//! SuperWoW's app half: the data its Lua functions read that only the app holds.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::superwow::{set_imports_dir, set_raid_marks, set_spells, SpellRow};

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::SpellStart, cast_event)
        .net_handler(K::SpellGo, cast_event)
        .net_handler(K::SpellFailedOther, cast_event)
        .net_handler(K::CastResult, cast_event)
        .net_handler(K::ChannelStart, cast_event);
    if let Some(home) = crate::local_state::home() {
        set_imports_dir(home.join("Imports"));
    }
    app.add_systems(Update, (seat_spell_table, publish_raid_marks, publish_tracked, mirror_fov));
}

/// `FoV`: the camera field in radians (SuperAPI's slider, 0.1 to 3.14), in place of the
/// reference's π/2 (`benilla_world::view::OCTO_FOV`).
fn mirror_fov(cvars: Option<Res<crate::cvars::Cvars>>) {
    let Some(cvars) = cvars else { return };
    if !cvars.is_changed() {
        return;
    }
    let fov = cvars
        .get("FoV")
        .map(crate::cvars::record_float)
        .filter(|f| f.is_finite() && *f > 0.0)
        .map_or(0.0, |f| f.clamp(0.1, 3.14));
    benilla_world::view::OCTO_FOV.store(fov.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Hand `SpellInfo` the whole `Spell.dbc` (name, rank, icon) and each spell's `SpellRange.dbc`
/// row, once, as soon as the client's spell catalogs have loaded.
fn seat_spell_table(spells: Option<Res<crate::ui_action::Spells>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(spells) = spells else { return };
    let rows: HashMap<u32, SpellRow> = spells
        .catalog
        .iter()
        .map(|(id, d)| {
            let range = spells.ranges.get(d.range_index).map(|r| (r.min, r.max));
            let row = SpellRow {
                name: d.name.clone(),
                rank: d.rank.clone().unwrap_or_default(),
                icon: d.icon.clone(),
                range,
            };
            (id, row)
        })
        .collect();
    set_spells(rows);
    *done = true;
}

/// Keep the `markN` tokens on the group's raid target board.
/// `TrackUnit`'s guids into the minimap's tracked set.
fn publish_tracked() {
    let Ok(src) = benilla_ui::script::octo_mods::superwow::TRACKED.read() else { return };
    if let Ok(mut dst) = crate::minimap::blips::OCTO_TRACKED.write() {
        if *dst != *src {
            *dst = src.clone();
        }
    }
}

fn publish_raid_marks(group: Option<Res<crate::ui_party::GroupState>>, mut last: Local<[u64; 8]>) {
    let Some(group) = group else { return };
    if group.raid_targets != *last {
        *last = group.raid_targets;
        set_raid_marks(group.raid_targets);
    }
}

/// SuperWoW's `UNIT_CASTEVENT(casterGuid, targetGuid, event, spellId, castDurationMs)` for every
/// unit's cast: "START" at a cast's start, "CAST" when it goes off, "FAIL" when it fails, and
/// "CHANNEL" when our channel starts. Guids are "0x" and 16 hex digits.
fn cast_event(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let (caster, target, kind, spell, ms) = match ev {
        E::SpellStart { caster, spell_id, cast_time_ms, target, .. } => {
            (caster, target.unwrap_or(0), "START", spell_id, cast_time_ms)
        }
        E::SpellGo { caster, spell_id, target, go_target, .. } => {
            (caster, target.or(go_target).unwrap_or(0), "CAST", spell_id, 0)
        }
        E::SpellFailedOther { caster, spell_id } => (caster, 0, "FAIL", spell_id, 0),
        E::CastResult { spell_id, success: false, .. } => {
            (me.0.unwrap_or(0), 0, "FAIL", spell_id, 0)
        }
        E::ChannelStart { spell_id, duration_ms } => {
            (me.0.unwrap_or(0), 0, "CHANNEL", spell_id, duration_ms)
        }
        _ => return,
    };
    if caster == 0 {
        return;
    }
    let guid = |g: u64| benilla_ui::script::ScriptValue::Str(format!("0x{g:016X}"));
    let args = vec![
        guid(caster),
        guid(target),
        benilla_ui::script::ScriptValue::Str(kind.to_string()),
        benilla_ui::script::ScriptValue::Int(i64::from(spell)),
        benilla_ui::script::ScriptValue::Int(i64::from(ms)),
    ];
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event("UNIT_CASTEVENT", args);
        }
    });
}
