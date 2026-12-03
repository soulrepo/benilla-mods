//! nampower's combat-log events (EVENTS.md, `spellevents.cpp`, `autoattack.cpp`, `auras.cpp`,
//! `unit.cpp`), each off the packet its handler hook reads: heals, energizes, spell damage,
//! misses (logs, proc resists, immunes and a spell go's missed targets), dispels, environmental
//! damage, damage shields, auto-attack rounds and unit deaths. The DLL's enable CVars gate nothing
//! an addon sees: registering the event is what turns them on (4.5.0 and later).

use bevy::prelude::*;
use benilla_protocol::SessionEvent as E;
use benilla_ui::script::ScriptValue as V;

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::SpellHealLog, log_events)
        .net_handler(K::SpellEnergizeLog, log_events)
        .net_handler(K::PeriodicAuraLog, log_events)
        .net_handler(K::SpellDamageLog, log_events)
        .net_handler(K::SpellLogMiss, log_events)
        .net_handler(K::ProcResist, log_events)
        .net_handler(K::SpellOrDamageImmune, log_events)
        .net_handler(K::SpellDispelLog, log_events)
        .net_handler(K::EnvironmentalDamageLog, log_events)
        .net_handler(K::DamageShield, log_events)
        .net_handler(K::AttackerState, log_events)
        .net_handler(K::SpellGo, log_events)
        .net_handler(K::AuraDuration, aura_duration)
        .add_systems(Update, fire_deaths);
    if let Ok(mut h) = crate::target::died::OCTO_UNIT_DIED.write() {
        *h = Some(|guid| {
            if let Ok(mut q) = DIED.lock() {
                q.push(guid);
            }
        });
    }
}

static DIED: std::sync::Mutex<Vec<u64>> = std::sync::Mutex::new(Vec::new());

fn g(guid: u64) -> V {
    V::Str(format!("0x{guid:016X}"))
}

fn n(v: impl Into<i64>) -> V {
    V::Int(v.into())
}

/// The spell's three effects and the aura a periodic damage tick names (3 or 89, as its effect
/// applies it), from Spell.dbc.
fn effect_aura(spell_id: u32, periodic: bool) -> String {
    use benilla_ui::script::octo_mods::nampower::spell::raw_cols;
    let effects = raw_cols(spell_id, 61, 3);
    let auras = raw_cols(spell_id, 91, 3);
    let aura = if periodic {
        auras.iter().copied().find(|a| *a == 3 || *a == 89).unwrap_or(3)
    } else {
        0
    };
    match effects {
        e if e.len() == 3 => format!("{},{},{},{aura}", e[0], e[1], e[2]),
        _ => format!("0,0,0,{aura}"),
    }
}

fn log_events(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let me = me.0.unwrap_or(0);
    let side = |guid: u64, a: &'static str, b: &'static str| if guid == me { a } else { b };
    let mut out: Vec<(&'static str, Vec<V>)> = Vec::new();
    let mut heal = |out: &mut Vec<(&'static str, Vec<V>)>, target: u64, caster: u64, spell: u32, amount: u32, crit: bool, periodic: bool| {
        let args = vec![g(target), g(caster), n(spell), n(amount), n(crit), n(periodic)];
        out.push((side(caster, "SPELL_HEAL_BY_SELF", "SPELL_HEAL_BY_OTHER"), args.clone()));
        if target == me {
            out.push(("SPELL_HEAL_ON_SELF", args));
        }
    };
    let energize = |out: &mut Vec<(&'static str, Vec<V>)>, target: u64, caster: u64, spell: u32, power: u32, amount: u32, periodic: bool| {
        let args = vec![g(target), g(caster), n(spell), n(power), n(amount), n(periodic)];
        out.push((side(caster, "SPELL_ENERGIZE_BY_SELF", "SPELL_ENERGIZE_BY_OTHER"), args.clone()));
        if target == me {
            out.push(("SPELL_ENERGIZE_ON_SELF", args));
        }
    };
    let damage = |out: &mut Vec<(&'static str, Vec<V>)>, target: u64, caster: u64, spell: u32, amount: u32, school: u32, absorb: u32, blocked: u32, resist: i32, periodic: bool, hit_info: u32| {
        out.push((
            side(caster, "SPELL_DAMAGE_EVENT_SELF", "SPELL_DAMAGE_EVENT_OTHER"),
            vec![
                g(target),
                g(caster),
                n(spell),
                n(amount),
                V::Str(format!("{absorb},{blocked},{resist}")),
                n(hit_info),
                n(school),
                V::Str(effect_aura(spell, periodic)),
            ],
        ));
    };
    let miss = |out: &mut Vec<(&'static str, Vec<V>)>, caster: u64, target: u64, spell: u32, info: u32| {
        out.push((side(caster, "SPELL_MISS_SELF", "SPELL_MISS_OTHER"), vec![g(caster), g(target), n(spell), n(info)]));
    };
    match ev {
        E::SpellHealLog(h) => heal(&mut out, h.target, h.healer, h.spell_id, h.amount, h.critical, false),
        E::SpellEnergizeLog(e) => energize(&mut out, e.target, e.caster, e.spell_id, e.power, e.amount, false),
        E::PeriodicAuraLog(p) => {
            // The hook reads the first tick alone.
            use benilla_protocol::messages::PeriodicTick as T;
            match p.ticks.first() {
                Some(T::Damage { amount, school, absorb, resist }) => {
                    damage(&mut out, p.target, p.caster, p.spell_id, *amount, *school, *absorb, 0, *resist, true, 0)
                }
                Some(T::Heal { amount }) => heal(&mut out, p.target, p.caster, p.spell_id, *amount, false, true),
                Some(T::Energize { power, amount }) => {
                    energize(&mut out, p.target, p.caster, p.spell_id, *power, *amount, true)
                }
                _ => {}
            }
        }
        E::SpellDamageLog(d) => damage(
            &mut out,
            d.target,
            d.attacker,
            d.spell_id,
            d.damage,
            u32::from(d.school),
            d.absorb,
            d.blocked,
            d.resist,
            false,
            d.hit_info,
        ),
        E::SpellLogMiss(m) => {
            // The hook reads the first target alone.
            if let Some((target, info)) = m.misses.first() {
                miss(&mut out, m.caster, *target, m.spell_id, u32::from(*info));
            }
        }
        E::ProcResist(o) => miss(&mut out, o.caster, o.target, o.spell_id, 2),
        E::SpellOrDamageImmune(o) => miss(&mut out, o.caster, o.target, o.spell_id, 7),
        E::SpellGo { caster, spell_id, misses, .. } => {
            for m in &misses {
                miss(&mut out, caster, m.target, spell_id, u32::from(m.info));
            }
        }
        E::SpellDispelLog(d) => {
            for id in d.spell_ids.iter().copied().filter(|id| *id != 0 && d.caster != 0) {
                out.push((
                    side(d.caster, "SPELL_DISPEL_BY_SELF", "SPELL_DISPEL_BY_OTHER"),
                    vec![g(d.caster), g(d.victim), n(id)],
                ));
            }
        }
        E::EnvironmentalDamageLog(e) if e.victim != 0 => out.push((
            side(e.victim, "ENVIRONMENTAL_DMG_SELF", "ENVIRONMENTAL_DMG_OTHER"),
            vec![g(e.victim), n(e.damage_type), n(e.damage), n(e.absorb), n(e.resist)],
        )),
        E::DamageShield(d) if d.victim != 0 => out.push((
            side(d.victim, "DAMAGE_SHIELD_SELF", "DAMAGE_SHIELD_OTHER"),
            vec![g(d.victim), g(d.attacker), n(d.damage), n(d.school)],
        )),
        E::AttackerState(a) => out.push((
            side(a.attacker, "AUTO_ATTACK_SELF", "AUTO_ATTACK_OTHER"),
            // The sub-damage count is the packet's; vmangos writes one block per swing.
            vec![
                g(a.attacker),
                g(a.victim),
                n(a.damage),
                n(a.hit_info),
                n(a.victim_state),
                n(1),
                n(a.blocked),
                n(a.absorb),
                n(a.resist as u32),
            ],
        )),
        _ => {}
    }
    if out.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for (name, args) in out {
            script.fire_event(name, args);
        }
    });
}

/// UNIT_DIED(guid), once per death line the client presents.
fn fire_deaths(mut vm: crate::script_calls::VmWith<()>) {
    let dead: Vec<u64> = match DIED.lock() {
        Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
        _ => return,
    };
    vm.run(|script| {
        let Some(script) = script else { return };
        for guid in dead {
            script.fire_event("UNIT_DIED", vec![g(guid)]);
        }
    });
}

/// BUFF/DEBUFF_UPDATE_DURATION_SELF (`CGBuffBar_UpdateDurationHook`, SMSG_UPDATE_AURA_DURATION):
/// slot, duration, the expiry on the `GetTime` clock in ms (0 with no duration), and the spell the
/// player's descriptor holds in the slot (0 for an aura not seated yet).
fn aura_duration(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    clock: Option<Res<crate::ui_script::UiClock>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let E::AuraDuration { slot, remaining_ms } = ev else { return };
    if slot >= 48 {
        return;
    }
    let now = clock.map_or(0, |c| (c.ui_now * 1000.0) as i64 & 0xFFFF_FFFF);
    let expiry = if remaining_ms > 0 { (now + i64::from(remaining_ms)) & 0xFFFF_FFFF } else { 0 };
    let spell = me
        .0
        .and_then(|g| {
            let units = benilla_ui::script::octo_mods::nampower::unitdata::UNITS.read().ok()?;
            units.as_ref()?.get(&g)?.get(0x2F + usize::from(slot)).copied()
        })
        .unwrap_or(0);
    let name = if slot < 32 { "BUFF_UPDATE_DURATION_SELF" } else { "DEBUFF_UPDATE_DURATION_SELF" };
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event(name, vec![n(slot), n(remaining_ms), n(expiry), n(spell)]);
        }
    });
}
