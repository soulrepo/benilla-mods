//! Casts of every unit in view, for ClassicAPI's `UNIT_SPELLCAST_*` events and
//! `UnitCastingInfo` / `UnitChannelInfo`: the spell packets as `CLASSICAPI_CAST_RAW(kind, ...)`,
//! which `ui/lua/casts.lua` turns into per-token events and the cast table.

use bevy::prelude::*;
use benilla_ui::script::ScriptValue as V;

fn g(v: u64) -> V {
    V::Str(format!("0x{v:016X}"))
}
fn i(v: impl Into<i64>) -> V {
    V::Int(v.into())
}
fn s(v: &str) -> V {
    V::Str(v.to_string())
}

pub(super) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::SpellStart, packet)
        .net_handler(K::SpellGo, packet)
        .net_handler(K::SpellFailedOther, packet)
        .net_handler(K::CastResult, packet)
        .net_handler(K::ChannelStart, packet)
        .net_handler(K::ChannelUpdate, packet)
        .net_handler(K::SpellDelayed, packet);
}

/// A channeled spell's duration in ms (its `SpellDuration` row's maximum), 0 for any other.
fn channel_ms(spells: Option<&crate::ui_action::Spells>, id: u32) -> i64 {
    let Some(spells) = spells else { return 0 };
    let Some(d) = spells.catalog.get(id) else { return 0 };
    if !d.tooltip_channeled() {
        return 0;
    }
    spells
        .durations
        .get(d.duration_index)
        .map_or(0, |r| i64::from(r.max_ms.max(r.base_ms).max(0)))
}

fn packet(
    In(ev): In<benilla_protocol::SessionEvent>,
    spells: Option<Res<crate::ui_action::Spells>>,
    me: Res<crate::net::SelfGuid>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let me = me.0.unwrap_or(0);
    let args = match ev {
        E::SpellStart { caster, spell_id, cast_time_ms, target, .. } if cast_time_ms > 0 => {
            vec![s("START"), g(caster), i(spell_id), i(cast_time_ms), g(target.unwrap_or(0))]
        }
        E::SpellGo { caster, spell_id, target, .. } => {
            vec![
                s("GO"), g(caster), i(spell_id), i(channel_ms(spells.as_deref(), spell_id)),
                g(target.unwrap_or(0)),
            ]
        }
        E::SpellFailedOther { caster, spell_id } => vec![s("FAILED"), g(caster), i(spell_id)],
        E::CastResult { spell_id, success: false, .. } => vec![s("FAILED"), g(me), i(spell_id)],
        E::ChannelStart { spell_id, duration_ms } => {
            vec![s("CHANNEL_START"), g(me), i(spell_id), i(duration_ms)]
        }
        E::ChannelUpdate { remaining_ms } => vec![s("CHANNEL_UPDATE"), g(me), i(0), i(remaining_ms)],
        E::SpellDelayed { caster, delay_ms } => vec![s("DELAYED"), g(caster), i(0), i(delay_ms)],
        _ => return,
    };
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event("CLASSICAPI_CAST_RAW", args);
        }
    });
}
