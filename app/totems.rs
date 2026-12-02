//! The player's totems for `GetTotemInfo` / `TargetTotem` (`ui/lua/totems.lua`): a spell-go of
//! ours with a `SUMMON_TOTEM_SLOTn` effect (87-90: fire, earth, water, air) is raised as
//! `CLASSICAPI_TOTEM(slot, spellId, durationMs)`; each frame the totem creature the slot's spell
//! created is found and its guid published for `TargetTotem`.

use bevy::prelude::*;
use benilla_ui::script::ScriptValue as V;

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::SpellGo, spell_go).add_systems(Update, find_totems);
}

/// The spell id each slot's totem came from, 0 for none.
static SLOT_SPELLS: std::sync::Mutex<[u32; 4]> = std::sync::Mutex::new([0; 4]);

fn spell_go(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let benilla_protocol::SessionEvent::SpellGo { caster, spell_id, .. } = ev else { return };
    if me.0 != Some(caster) {
        return;
    }
    let Some(spells) = spells else { return };
    let Some(d) = spells.catalog.get(spell_id) else { return };
    let Some(slot) = d.effects.iter().find_map(|e| (87..=90).contains(e).then(|| e - 86)) else {
        return;
    };
    let duration = spells.durations.get(d.duration_index).map_or(0, |r| r.base_ms.max(0));
    if let Ok(mut s) = SLOT_SPELLS.lock() {
        s[(slot - 1) as usize] = spell_id;
    }
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event(
                "CLASSICAPI_TOTEM",
                vec![V::Int(i64::from(slot)), V::Int(i64::from(spell_id)), V::Int(i64::from(duration))],
            );
        }
    });
}

fn find_totems(
    me: Res<crate::net::SelfGuid>,
    units: Query<(&crate::net::Guid, &crate::net::ObjectStore)>,
) {
    use benilla_ui::script::octo_mods::classicapi::player::TOTEM_GUIDS;
    let Some(me) = me.0 else { return };
    let spells = SLOT_SPELLS.lock().map(|s| *s).unwrap_or([0; 4]);
    let mut found = [0u64; 4];
    if spells.iter().any(|s| *s != 0) {
        for (guid, store) in &units {
            if store.0.unit_created_by() != Some(me) {
                continue;
            }
            let by = store.0.unit_created_by_spell().unwrap_or(0);
            if let Some(i) = spells.iter().position(|s| *s != 0 && *s == by) {
                found[i] = guid.0;
            }
        }
    }
    if let Ok(mut t) = TOTEM_GUIDS.lock() {
        *t = found;
    }
}
