//! School lockouts (ClassicAPI's `src/lossofcontrol/Info.cpp`): an interrupt's
//! `ProhibitSpellSchool` reaches 1.12 as one `SMSG_SPELL_COOLDOWN` for the player listing every
//! spell of the school at one duration. Two or more spells, one duration, is a lockout of the
//! first spell's school, raised as `CLASSICAPI_SCHOOL_LOCK(school, ms)`.

use bevy::prelude::*;
use benilla_ui::script::ScriptValue as V;

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::SpellCooldowns, on_cooldowns);
}

fn on_cooldowns(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let benilla_protocol::SessionEvent::SpellCooldowns { caster, cooldowns } = ev else { return };
    if me.0 != Some(caster) || cooldowns.len() < 2 {
        return;
    }
    let ms = cooldowns[0].1;
    if ms == 0 || cooldowns.iter().any(|(_, d)| *d != ms) {
        return;
    }
    let Some(school) = spells
        .as_deref()
        .and_then(|s| cooldowns.iter().find_map(|(id, _)| s.catalog.get(*id).map(|d| d.school)))
        .filter(|s| *s < 7)
    else {
        return;
    };
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event(
                "CLASSICAPI_SCHOOL_LOCK",
                vec![V::Int(i64::from(school)), V::Int(i64::from(ms))],
            );
        }
    });
}
