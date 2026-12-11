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

/// `amountMissed`, the miss suffix's third value: a number for the three misses that carry an
/// amount (ClassicAPI's `SetMissInfo` → `INFO_MISS_RESISTED` / `_BLOCKED` / `_ABSORBED`), else nil.
fn miss_amount(miss: &str, amount: impl Into<i64>) -> V {
    if matches!(miss, "RESIST" | "BLOCK" | "ABSORB") { i(amount) } else { V::Nil }
}

/// A spell hit that did no damage, as ClassicAPI's `SpellDamage` logs it: a miss of whichever
/// of absorbed, blocked and resisted is not zero, in that order; nothing when all are.
fn zero_damage_miss(absorb: u32, blocked: u32, resist: i32) -> Option<(&'static str, i64)> {
    if absorb != 0 {
        Some(("ABSORB", absorb.into()))
    } else if blocked != 0 {
        Some(("BLOCK", blocked.into()))
    } else if resist != 0 {
        Some(("RESIST", resist.into()))
    } else {
        None
    }
}

/// `SMSG_ATTACKERSTATEUPDATE` as ClassicAPI v1.24.5 logs it (`combatlog/Packets.cpp`): a swing
/// with damage on a normal or blocking victim is `SWING_DAMAGE`; otherwise the miss its hit flags
/// (miss `0x10`, absorb `0x20`, resist `0x40`) or victim state name, with the absorbed, resisted
/// or blocked amount. A no-damage swing with a blocked amount is a block; a melee spell's
/// non-normal outcome is the spell log's to report.
fn swing(a: &benilla_protocol::messages::AttackerState) -> Option<Vec<V>> {
    let off_hand = b(a.hit_info & 0x4 != 0);
    let state = if a.damage == 0 && a.blocked != 0 { 5 } else { a.victim_state };
    if a.melee_spell_id != 0 && state != 1 {
        return None;
    }
    if matches!(state, 1 | 5) && a.damage != 0 {
        return Some(vec![
            s("SWING_DAMAGE"), g(a.attacker), g(a.victim),
            i(a.damage), i(-1), i(1i64 << a.school.min(6)),
            i(a.resist.max(0)), i(a.blocked), i(a.absorb),
            b(a.hit_info & 0x80 != 0), b(a.hit_info & 0x4000 != 0), b(a.hit_info & 0x8000 != 0),
            off_hand,
        ]);
    }
    let (miss, amount): (&str, i64) = if a.hit_info & 0x10 != 0 {
        ("MISS", 0)
    } else if a.hit_info & 0x20 != 0 {
        ("ABSORB", a.absorb.into())
    } else if a.hit_info & 0x40 != 0 {
        ("RESIST", a.resist.into())
    } else {
        match state {
            2 => ("DODGE", 0),
            3 => ("PARRY", 0),
            5 => ("BLOCK", a.blocked.into()),
            6 => ("EVADE", 0),
            7 => ("IMMUNE", 0),
            8 => ("DEFLECT", 0),
            _ => return None,
        }
    };
    Some(vec![s("SWING_MISSED"), g(a.attacker), g(a.victim), s(miss), off_hand, miss_amount(miss, amount)])
}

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
        E::AttackerState(a) => out.extend(swing(&a)),
        E::SpellDamageLog(d) => {
            let (name, school) = spell(sp, d.spell_id);
            if d.damage == 0 {
                let sub = if d.periodic { "SPELL_PERIODIC_MISSED" } else { "SPELL_MISSED" };
                if let Some((miss, amount)) = zero_damage_miss(d.absorb, d.blocked, d.resist) {
                    out.push(vec![
                        s(sub), g(d.attacker), g(d.target), i(d.spell_id), name, school,
                        s(miss), V::Nil, i(amount),
                    ]);
                }
                return fire(&mut vm, out);
            }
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
                    school.clone(), s(miss), V::Nil, miss_amount(miss, 0),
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

#[cfg(test)]
mod tests {
    use super::*;
    use benilla_protocol::messages::AttackerState;

    fn swing_of(hit_info: u32, damage: u32, victim_state: u32, blocked: u32) -> AttackerState {
        AttackerState {
            attacker: 1,
            victim: 2,
            hit_info,
            damage,
            victim_state,
            absorb: 7,
            resist: 9,
            blocked,
            melee_spell_id: 0,
            school: 0,
        }
    }

    /// The miss suffix as pfUI's combat log reads it: `missType, isOffHand, amountMissed`.
    fn suffix(row: &[V]) -> (String, Option<i64>) {
        let V::Str(miss) = &row[3] else { panic!("{row:?}") };
        let amount = match &row[5] {
            V::Int(n) => Some(*n),
            V::Nil => None,
            other => panic!("{other:?}"),
        };
        (miss.clone(), amount)
    }

    /// A blocked, absorbed or resisted swing carries its amount, which pfUI formats into
    /// `TEXT_MODE_A_STRING_RESULT_*`; a nil there was `bad argument #2 to 'format'`.
    #[test]
    fn a_swing_miss_carries_its_amount() {
        let row = swing(&swing_of(0, 0, 5, 30)).expect("a block");
        assert_eq!(suffix(&row), ("BLOCK".into(), Some(30)));
        let row = swing(&swing_of(0, 0, 1, 12)).expect("no damage and a blocked amount is a block");
        assert_eq!(suffix(&row), ("BLOCK".into(), Some(12)));
        let row = swing(&swing_of(0x20, 0, 1, 0)).expect("an absorb");
        assert_eq!(suffix(&row), ("ABSORB".into(), Some(7)));
        let row = swing(&swing_of(0x40, 0, 1, 0)).expect("a resist");
        assert_eq!(suffix(&row), ("RESIST".into(), Some(9)));
        let row = swing(&swing_of(0, 0, 2, 0)).expect("a dodge");
        assert_eq!(suffix(&row), ("DODGE".into(), None));
        let row = swing(&swing_of(0x10, 0, 1, 0)).expect("a miss");
        assert_eq!(suffix(&row), ("MISS".into(), None));
    }

    #[test]
    fn a_partly_blocked_hit_is_damage_and_a_melee_spells_dodge_is_not_logged() {
        let row = swing(&swing_of(0x80, 50, 5, 10)).expect("a hit");
        assert!(matches!(&row[0], V::Str(e) if e == "SWING_DAMAGE"));
        assert!(matches!(row[9], V::Int(1)), "0x80 is the crit");
        let mut hs = swing_of(0, 0, 2, 0);
        hs.melee_spell_id = 78;
        assert!(swing(&hs).is_none());
    }

    #[test]
    fn a_spell_miss_amount_is_zero_or_nil() {
        assert!(matches!(miss_amount("RESIST", 0), V::Int(0)));
        assert!(matches!(miss_amount("DODGE", 0), V::Nil));
        assert_eq!(zero_damage_miss(0, 0, 40), Some(("RESIST", 40)));
        assert_eq!(zero_damage_miss(0, 0, 0), None);
    }
}
