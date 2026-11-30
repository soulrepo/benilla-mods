//! ClassicAPI's combat log engine, app half: the combat packets benilla already decodes, turned
//! into the later clients' sub-events (SWING_DAMAGE, SPELL_DAMAGE, SPELL_HEAL, ...) and handed to
//! the Lua half as the internal event `CLASSICAPI_COMBAT_LOG_RAW(subevent, srcGuid, dstGuid,
//! suffix...)`. The Lua half (`ui/lua/combatlog.lua`) names the units, works out their flags,
//! keeps the entries and fires `COMBAT_LOG_EVENT` / `COMBAT_LOG_EVENT_UNFILTERED`.

use bevy::prelude::*;
use benilla_ui::script::ScriptValue as V;

use crate::net::handlers::NetHandlerApp as _;

pub(super) fn build(app: &mut App) {
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::AttackerState, packet)
        .net_handler(K::SpellDamageLog, packet)
        .net_handler(K::PeriodicAuraLog, packet)
        .net_handler(K::SpellHealLog, packet)
        .net_handler(K::SpellEnergizeLog, packet)
        .net_handler(K::SpellLogMiss, packet)
        .net_handler(K::SpellGo, packet)
        .net_handler(K::SpellStart, packet)
        .net_handler(K::PartyKillLog, packet)
        .net_handler(K::EnvironmentalDamageLog, packet);
    app.add_systems(Update, auras);
}

fn g(v: u64) -> V {
    V::Str(format!("0x{v:016X}"))
}
fn i(v: impl Into<i64>) -> V {
    V::Int(v.into())
}
fn s(v: &str) -> V {
    V::Str(v.to_string())
}
fn b(v: bool) -> V {
    if v { V::Int(1) } else { V::Nil }
}

const MISS_TYPES: [&str; 12] = [
    "MISS", "MISS", "RESIST", "DODGE", "PARRY", "BLOCK", "EVADE", "IMMUNE", "IMMUNE", "DEFLECT",
    "ABSORB", "REFLECT",
];

fn spell(spells: Option<&crate::ui_action::Spells>, id: u32) -> (V, V) {
    match spells.and_then(|s| s.catalog.get(id)) {
        Some(d) => (s(&d.name), i(1i64 << d.school.min(6))),
        None => (V::Nil, i(1)),
    }
}

fn packet(
    In(ev): In<benilla_protocol::SessionEvent>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let sp = spells.as_deref();
    let mut out: Vec<Vec<V>> = Vec::new();
    match ev {
        E::AttackerState(a) => {
            let school = i(1i64 << a.school.min(6));
            if a.damage == 0 && (a.hit_info & 0x10 != 0 || matches!(a.victim_state, 2 | 3 | 5 | 6 | 7 | 8)) {
                let miss = match a.victim_state {
                    2 => "DODGE",
                    3 => "PARRY",
                    5 => "BLOCK",
                    6 => "EVADE",
                    7 => "IMMUNE",
                    8 => "DEFLECT",
                    _ => "MISS",
                };
                out.push(vec![s("SWING_MISSED"), g(a.attacker), g(a.victim), s(miss), b(a.hit_info & 0x4 != 0), V::Nil]);
            } else {
                out.push(vec![
                    s("SWING_DAMAGE"), g(a.attacker), g(a.victim),
                    i(a.damage), i(-1), school,
                    i(a.resist.max(0)), i(a.blocked), i(a.absorb),
                    b(a.hit_info & 0x200 != 0), b(a.hit_info & 0x4000 != 0), b(a.hit_info & 0x8000 != 0),
                    b(a.hit_info & 0x4 != 0),
                ]);
            }
        }
        E::SpellDamageLog(d) => {
            let (name, school) = spell(sp, d.spell_id);
            let sub = if d.periodic { "SPELL_PERIODIC_DAMAGE" } else { "SPELL_DAMAGE" };
            out.push(vec![
                s(sub), g(d.attacker), g(d.target), i(d.spell_id), name, school.clone(),
                i(d.damage), i(-1), i(1i64 << u32::from(d.school).min(6)),
                i(d.resist.max(0)), i(d.blocked), i(d.absorb), b(d.hit_info & 0x2 != 0), V::Nil, V::Nil,
            ]);
        }
        E::PeriodicAuraLog(p) => {
            let (name, school) = spell(sp, p.spell_id);
            for t in &p.ticks {
                use benilla_protocol::messages::PeriodicTick as T;
                let row = match *t {
                    T::Damage { amount, school: sc, absorb, resist } => vec![
                        s("SPELL_PERIODIC_DAMAGE"), g(p.caster), g(p.target), i(p.spell_id), name.clone(),
                        school.clone(), i(amount), i(-1), i(1i64 << sc.min(6)), i(resist.max(0)), i(0),
                        i(absorb), V::Nil, V::Nil, V::Nil,
                    ],
                    T::Heal { amount } => vec![
                        s("SPELL_PERIODIC_HEAL"), g(p.caster), g(p.target), i(p.spell_id), name.clone(),
                        school.clone(), i(amount), i(0), i(0), V::Nil,
                    ],
                    T::Energize { power, amount } | T::ManaLeech { power, amount, .. } => vec![
                        s("SPELL_PERIODIC_ENERGIZE"), g(p.caster), g(p.target), i(p.spell_id), name.clone(),
                        school.clone(), i(amount), i(0), i(power),
                    ],
                };
                out.push(row);
            }
        }
        E::SpellHealLog(h) => {
            let (name, school) = spell(sp, h.spell_id);
            out.push(vec![
                s("SPELL_HEAL"), g(h.healer), g(h.target), i(h.spell_id), name, school,
                i(h.amount), i(0), i(0), b(h.critical),
            ]);
        }
        E::SpellEnergizeLog(e) => {
            let (name, school) = spell(sp, e.spell_id);
            out.push(vec![
                s("SPELL_ENERGIZE"), g(e.caster), g(e.target), i(e.spell_id), name, school,
                i(e.amount), i(0), i(e.power),
            ]);
        }
        E::SpellLogMiss(m) => {
            let (name, school) = spell(sp, m.spell_id);
            for (target, reason) in &m.misses {
                let miss = MISS_TYPES.get(*reason as usize).copied().unwrap_or("MISS");
                out.push(vec![
                    s("SPELL_MISSED"), g(m.caster), g(*target), i(m.spell_id), name.clone(),
                    school.clone(), s(miss), V::Nil, V::Nil,
                ]);
            }
        }
        E::SpellGo { caster, spell_id, target, go_target, .. } => {
            let (name, school) = spell(sp, spell_id);
            out.push(vec![
                s("SPELL_CAST_SUCCESS"), g(caster), g(target.or(go_target).unwrap_or(0)),
                i(spell_id), name, school,
            ]);
        }
        E::SpellStart { caster, spell_id, target, .. } => {
            let (name, school) = spell(sp, spell_id);
            out.push(vec![
                s("SPELL_CAST_START"), g(caster), g(target.unwrap_or(0)), i(spell_id), name, school,
            ]);
        }
        E::PartyKillLog(k) => {
            out.push(vec![s("PARTY_KILL"), g(k.killer), g(k.victim)]);
            out.push(vec![s("UNIT_DIED"), g(0), g(k.victim)]);
        }
        E::EnvironmentalDamageLog(e) => {
            let kind = match e.damage_type {
                0 => "Fatigue",
                1 => "Drowning",
                2 => "Falling",
                3 => "Lava",
                4 => "Slime",
                5 => "Fire",
                _ => "Falling",
            };
            out.push(vec![
                s("ENVIRONMENTAL_DAMAGE"), g(0), g(e.victim), s(kind), i(e.damage), i(-1), i(1),
                i(e.resist.max(0)), i(0), i(e.absorb), V::Nil, V::Nil, V::Nil,
            ]);
        }
        _ => return,
    }
    fire(&mut vm, out);
}

fn fire(vm: &mut crate::script_calls::VmWith<()>, rows: Vec<Vec<V>>) {
    if rows.is_empty() {
        return;
    }
    vm.run(|script| {
        if let Some(script) = script {
            for row in rows {
                script.fire_event("CLASSICAPI_COMBAT_LOG_RAW", row);
            }
        }
    });
}

/// SPELL_AURA_APPLIED / REMOVED (and _DOSE) off each unit's aura slots, compared frame to frame.
fn auras(
    units: Query<(&crate::net::Guid, &crate::net::ObjectStore), Changed<crate::net::ObjectStore>>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut seen: Local<std::collections::HashMap<u64, [(u32, u8); 48]>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let sp = spells.as_deref();
    let mut out = Vec::new();
    for (guid, store) in &units {
        let mut now = [(0u32, 0u8); 48];
        for a in store.0.unit_auras() {
            now[a.slot as usize] = (a.spell_id, a.stacks);
        }
        let Some(was) = seen.insert(guid.0, now) else { continue };
        for slot in 0..48 {
            let (old, new) = (was[slot], now[slot]);
            if old == new {
                continue;
            }
            let kind = s(if slot < 32 { "BUFF" } else { "DEBUFF" });
            let mut row = |sub: &str, id: u32, extra: Option<u8>| {
                let (name, school) = spell(sp, id);
                let mut r = vec![s(sub), g(0), g(guid.0), i(id), name, school, kind.clone()];
                if let Some(n) = extra {
                    r.push(i(n));
                }
                out.push(r);
            };
            if old.0 != 0 && old.0 != new.0 {
                row("SPELL_AURA_REMOVED", old.0, None);
            }
            if new.0 != 0 && old.0 != new.0 {
                row("SPELL_AURA_APPLIED", new.0, None);
            } else if new.0 != 0 && new.1 != old.1 {
                let sub = if new.1 > old.1 { "SPELL_AURA_APPLIED_DOSE" } else { "SPELL_AURA_REMOVED_DOSE" };
                row(sub, new.0, Some(new.1));
            }
        }
    }
    fire(&mut vm, out);
}
