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
        .net_handler(K::EnvironmentalDamageLog, packet)
        .net_handler(K::SpellLogExecute, packet)
        .net_handler(K::SpellInstaKillLog, packet)
        .net_handler(K::DamageShield, packet)
        .net_handler(K::SpellOrDamageImmune, packet)
        .net_handler(K::ProcResist, packet)
        .net_handler(K::SpellDispelLog, packet)
        .net_handler(K::DispelFailed, packet)
        .net_handler(K::AuraDuration, aura_refresh);
    app.init_resource::<AuraSeen>();
    if let Ok(mut q) = crate::ui_action::OCTO_CAST_FAIL_LOG.lock() {
        q.get_or_insert_with(Vec::new);
    }
    app.add_systems(Update, (auras, cast_failed));
}

fn g(v: u64) -> V {
    V::Str(benilla_ui::script::octo_mods::classicapi::auras::guid_string(v))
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

/// `Ranged`: `AttributesEx3 0x8000`, a ranged weapon's spell (Auto Shot, Aimed Shot, Shoot).
fn ranged(spells: Option<&crate::ui_action::Spells>, id: u32) -> bool {
    spells.and_then(|s| s.catalog.get(id)).is_some_and(|d| d.attributes_ex3 & 0x8000 != 0)
}

/// `Spell::Lookup::HasEffect`.
fn has_effect(spells: Option<&crate::ui_action::Spells>, id: u32, effects: &[u32]) -> bool {
    spells.and_then(|s| s.catalog.get(id)).is_some_and(|d| d.effects.iter().any(|e| effects.contains(e)))
}

/// `RecentCasts`: the newest 16 casts and the units each hit, for a line that names no caster.
#[derive(Default)]
struct RecentCasts(std::collections::VecDeque<(f64, u64, u32, Vec<u64>)>);

/// `kWindowMs`: a cast is of use for the server tick after its go.
const RECENT_WINDOW: f64 = 1.0;

impl RecentCasts {
    fn record(&mut self, now: f64, caster: u64, spell: u32, hits: Vec<u64>) {
        if spell == 0 || hits.is_empty() {
            return;
        }
        if self.0.len() == 16 {
            self.0.pop_front();
        }
        self.0.push_back((now, caster, spell, hits));
    }

    /// `CasterOf`: who cast `spell` at `target` last, within the window; 0 for nobody.
    fn caster_of(&self, now: f64, spell: u32, target: u64) -> u64 {
        (self.0.iter().rev())
            .take_while(|c| now - c.0 <= RECENT_WINDOW)
            .find(|c| c.2 == spell && c.3.contains(&target))
            .map_or(0, |c| c.1)
    }

    /// `SpellByEffect`: the newest cast by `caster` that hit `target` within the window and has
    /// one of the effects; 0 for none.
    fn spell_by_effect(&self, now: f64, caster: u64, target: u64, ok: impl Fn(u32) -> bool) -> u32 {
        (self.0.iter().rev())
            .take_while(|c| now - c.0 <= RECENT_WINDOW)
            .find(|c| c.1 == caster && c.3.contains(&target) && ok(c.2))
            .map_or(0, |c| c.2)
    }
}

/// The aura slots each unit held last frame (`auras`), which a duration packet reads to tell a
/// refresh from an application.
#[derive(Resource, Default)]
struct AuraSeen(std::collections::HashMap<u64, [(u32, u8); 48]>);

/// `Hidden`: a spell the combat log leaves out, `DO_NOT_DISPLAY` or `DO_NOT_LOG`, or one with no
/// record or name.
fn hidden(spells: Option<&crate::ui_action::Spells>, id: u32) -> bool {
    spells.and_then(|s| s.catalog.get(id)).is_none_or(|d| d.attributes & 0x180 != 0 || d.name.is_empty())
}

/// `DisplayAmount`: rage counts in tenths.
fn display_amount(amount: i64, power: u32) -> i64 {
    if power == 1 { amount / 10 } else { amount }
}

/// The summoning effects, whose row is the summoned object (`Execute.cpp`'s `Summon`).
const SUMMONS: [u32; 18] = [28, 41, 42, 50, 56, 73, 74, 76, 87, 88, 89, 90, 97, 104, 105, 106, 107, 112];

/// `SMSG_SPELLLOGEXECUTE` as ClassicAPI logs it (`combatlog/Execute.cpp`): drains and leeches,
/// extra attacks, interrupts, durability losses, resurrections and summons.
fn execute(
    x: &benilla_protocol::messages::SpellLogExecute,
    sp: Option<&crate::ui_action::Spells>,
    item_name: &dyn Fn(u32) -> Option<String>,
) -> Vec<Vec<V>> {
    use benilla_protocol::messages::ExecuteLog as X;
    let mut out = Vec::new();
    if hidden(sp, x.spell_id) {
        return out;
    }
    let (name, school) = spell(sp, x.spell_id);
    let row = |sub: &str, target: u64, suffix: Vec<V>| {
        let mut r = vec![s(sub), g(x.caster), g(target), i(x.spell_id), name.clone(), school.clone()];
        r.extend(suffix);
        r
    };
    let periodic = sp.and_then(|s| s.catalog.get(x.spell_id)).is_some_and(|d| d.attributes_ex3 & 0x0200_0000 != 0);
    for (effect, rows) in &x.effects {
        for r in rows {
            match *r {
                X::PowerDrain { target, amount, power, multiplier } if *effect == 8 && amount != 0 => {
                    let extra = (amount as f32 * multiplier) as i64;
                    let sub = match (extra != 0, periodic) {
                        (true, true) => "SPELL_PERIODIC_LEECH",
                        (true, false) => "SPELL_LEECH",
                        (false, true) => "SPELL_PERIODIC_DRAIN",
                        (false, false) => "SPELL_DRAIN",
                    };
                    let amount = display_amount(amount.into(), power);
                    out.push(row(sub, target, vec![i(amount), i(power), i(display_amount(extra, power))]));
                }
                X::ExtraAttacks { target, count } if count != 0 => {
                    out.push(row("SPELL_EXTRA_ATTACKS", target, vec![i(count)]));
                }
                X::InterruptCast { target, spell_id } if !hidden(sp, spell_id) => {
                    let (extra_name, extra_school) = spell(sp, spell_id);
                    out.push(row("SPELL_INTERRUPT", target, vec![i(spell_id), extra_name, extra_school]));
                }
                X::DurabilityDamage { target, item_entry: -1, slot: -1 } => {
                    out.push(row("SPELL_DURABILITY_DAMAGE_ALL", target, Vec::new()));
                }
                X::DurabilityDamage { target, item_entry, .. } => {
                    let item = u32::try_from(item_entry).ok().and_then(item_name).map_or(V::Nil, |n| s(&n));
                    out.push(row("SPELL_DURABILITY_DAMAGE", target, vec![i(item_entry), item]));
                }
                X::Target { target } if matches!(*effect, 18 | 113) => {
                    out.push(row("SPELL_RESURRECT", target, Vec::new()));
                }
                X::Target { target } if SUMMONS.contains(effect) && target != 0 => {
                    let object = matches!(benilla_protocol::guid::high(target), 0xF110 | 0xF100);
                    out.push(row(if object { "SPELL_CREATE" } else { "SPELL_SUMMON" }, target, Vec::new()));
                }
                _ => {}
            }
        }
    }
    out
}

fn packet(
    In(ev): In<benilla_protocol::SessionEvent>,
    spells: Option<Res<crate::ui_action::Spells>>,
    items: Option<Res<crate::items::Items>>,
    time: Res<Time<Real>>,
    units: Query<(&crate::net::Guid, &crate::net::ObjectStore)>,
    mut recent: Local<RecentCasts>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let sp = spells.as_deref();
    let now = time.elapsed_secs_f64();
    let mut out: Vec<Vec<V>> = Vec::new();
    match ev {
        E::SpellLogExecute(x) => {
            let item_name = |id: u32| {
                let items = items.as_deref()?;
                items.template(id, 0, crate::query_cache::Ask::Read).map(|t| t.name.clone())
            };
            out = execute(&x, sp, &item_name);
        }
        E::SpellInstaKillLog(k) => {
            if !hidden(sp, k.spell_id) {
                let (name, school) = spell(sp, k.spell_id);
                let caster = recent.caster_of(now, k.spell_id, k.victim);
                out.push(vec![s("SPELL_INSTAKILL"), g(caster), g(k.victim), i(k.spell_id), name, school]);
            }
        }
        E::AttackerState(a) => out.extend(swing(&a)),
        E::SpellDamageLog(d) => {
            let (name, school) = spell(sp, d.spell_id);
            // `SPELL_HIT_SPLIT`: UnitCombatLogSplitDamage.
            if d.hit_info & 0x8 != 0 {
                if !hidden(sp, d.spell_id) {
                    out.push(vec![
                        s("DAMAGE_SPLIT"), g(d.attacker), g(d.target), i(d.spell_id), name, school,
                        i(d.damage), i(-1), i(1i64 << u32::from(d.school).min(6)),
                        i(d.resist.max(0)), i(d.blocked), i(d.absorb), b(d.hit_info & 0x2 != 0), V::Nil, V::Nil,
                    ]);
                }
                return fire(&mut vm, out);
            }
            let rng = !d.periodic && ranged(sp, d.spell_id);
            if d.damage == 0 {
                let sub = match (d.periodic, rng) {
                    (true, _) => "SPELL_PERIODIC_MISSED",
                    (false, true) => "RANGE_MISSED",
                    (false, false) => "SPELL_MISSED",
                };
                if let Some((miss, amount)) = zero_damage_miss(d.absorb, d.blocked, d.resist) {
                    out.push(vec![
                        s(sub), g(d.attacker), g(d.target), i(d.spell_id), name, school,
                        s(miss), V::Nil, i(amount),
                    ]);
                }
                return fire(&mut vm, out);
            }
            let sub = match (d.periodic, rng) {
                (true, _) => "SPELL_PERIODIC_DAMAGE",
                (false, true) => "RANGE_DAMAGE",
                (false, false) => "SPELL_DAMAGE",
            };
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
            let sub = if ranged(sp, m.spell_id) { "RANGE_MISSED" } else { "SPELL_MISSED" };
            for (target, reason) in &m.misses {
                let miss = MISS_TYPES.get(*reason as usize).copied().unwrap_or("MISS");
                out.push(vec![
                    s(sub), g(m.caster), g(*target), i(m.spell_id), name.clone(),
                    school.clone(), s(miss), V::Nil, miss_amount(miss, 0),
                ]);
            }
        }
        E::SpellGo { caster, spell_id, target, go_target, hits, .. } => {
            recent.record(now, caster, spell_id, hits);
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
        // `SMSG_SPELLDAMAGESHIELD`: the shield's bearer hits the striker; the spell is the
        // bearer's one damage-shield aura of that school, none when it has two.
        E::DamageShield(d) => {
            let school_mask = 1i64 << d.school.min(6);
            let mut found = None;
            let mut many = false;
            if let Some((_, store)) = units.iter().find(|(gd, _)| gd.0 == d.victim) {
                for a in store.0.unit_auras() {
                    let Some(r) = sp.and_then(|s| s.catalog.get(a.spell_id)) else { continue };
                    if r.school == d.school && r.effect_apply_aura.contains(&15) {
                        if found.is_some_and(|f| f != a.spell_id) {
                            many = true;
                        }
                        found = Some(a.spell_id);
                    }
                }
            }
            let id = found.filter(|&f| !many && !hidden(sp, f)).unwrap_or(0);
            let (name, _) = if id != 0 { spell(sp, id) } else { (V::Nil, V::Nil) };
            out.push(vec![
                s("DAMAGE_SHIELD"), g(d.victim), g(d.attacker), i(id), name, i(school_mask),
                i(d.damage), i(-1), i(school_mask), i(0), i(0), i(0), V::Nil, V::Nil, V::Nil,
            ]);
        }
        // `SMSG_SPELLORDAMAGE_IMMUNE`: an IMMUNE miss, DAMAGE_SHIELD_MISSED unless the debug byte.
        E::SpellOrDamageImmune(m) => {
            if !hidden(sp, m.spell_id) {
                let (name, school) = spell(sp, m.spell_id);
                let sub = if m.log_format != 0 { "SPELL_PERIODIC_MISSED" } else { "DAMAGE_SHIELD_MISSED" };
                out.push(vec![s(sub), g(m.caster), g(m.target), i(m.spell_id), name, school, s("IMMUNE"), V::Nil, V::Nil]);
            }
        }
        // `SMSG_PROCRESIST`: a resisted proc.
        E::ProcResist(m) => {
            if !hidden(sp, m.spell_id) {
                let (name, school) = spell(sp, m.spell_id);
                out.push(vec![s("SPELL_MISSED"), g(m.caster), g(m.target), i(m.spell_id), name, school, s("RESIST"), V::Nil, i(0)]);
            }
        }
        // `SMSG_SPELLDISPELLOG` / `SMSG_DISPEL_FAILED`: one row per dispelled spell, the spell the
        // caster's recent dispel cast at the target (effects 38, 108) when one was seen.
        E::SpellDispelLog(x) => {
            let by = recent.spell_by_effect(now, x.caster, x.victim, |id| has_effect(sp, id, &[38, 108]));
            let (by_name, by_school) = if by != 0 && !hidden(sp, by) { spell(sp, by) } else { (V::Nil, i(0)) };
            let by = if by != 0 && !hidden(sp, by) { by } else { 0 };
            let slots: Vec<(u32, u8)> = units
                .iter()
                .find(|(gd, _)| gd.0 == x.victim)
                .map(|(_, st)| st.0.unit_auras().map(|a| (a.spell_id, a.slot)).collect())
                .unwrap_or_default();
            for &d in &x.spell_ids {
                if hidden(sp, d) {
                    continue;
                }
                let (n, sc) = spell(sp, d);
                let harmful = slots.iter().any(|&(id, slot)| id == d && slot >= 32);
                out.push(vec![
                    s("SPELL_DISPEL"), g(x.caster), g(x.victim), i(by), by_name.clone(), by_school.clone(),
                    i(d), n, sc, s(if harmful { "DEBUFF" } else { "BUFF" }),
                ]);
            }
        }
        E::DispelFailed(x) => {
            let by = recent.spell_by_effect(now, x.caster, x.victim, |id| has_effect(sp, id, &[38, 108]));
            let (by_name, by_school) = if by != 0 && !hidden(sp, by) { spell(sp, by) } else { (V::Nil, i(0)) };
            let by = if by != 0 && !hidden(sp, by) { by } else { 0 };
            for &d in &x.spell_ids {
                if hidden(sp, d) {
                    continue;
                }
                let (n, sc) = spell(sp, d);
                out.push(vec![
                    s("SPELL_DISPEL_FAILED"), g(x.caster), g(x.victim), i(by), by_name.clone(), by_school.clone(),
                    i(d), n, sc,
                ]);
            }
        }
        _ => return,
    }
    fire(&mut vm, out);
}

/// `SPELL_AURA_REFRESH` (`Auras.cpp`): a duration packet for a slot of mine that held the same
/// spell at the same stacks last frame is a recast's refresh; a new application or a stack change
/// is the slot diff's to log.
fn aura_refresh(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Query<(&crate::net::Guid, &crate::net::ObjectStore), With<crate::net::SelfPlayer>>,
    seen: Res<AuraSeen>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let benilla_protocol::SessionEvent::AuraDuration { slot, .. } = ev else { return };
    let Ok((guid, store)) = me.single() else { return };
    let Some(a) = store.0.unit_auras().find(|a| a.slot == slot) else { return };
    let Some(was) = seen.0.get(&guid.0).map(|w| w[slot as usize]) else { return };
    let sp = spells.as_deref();
    if was != (a.spell_id, a.stacks) || a.spell_id == 0 || hidden(sp, a.spell_id) {
        return;
    }
    let (name, school) = spell(sp, a.spell_id);
    let kind = s(if slot < 32 { "BUFF" } else { "DEBUFF" });
    fire(&mut vm, vec![vec![s("SPELL_AURA_REFRESH"), g(0), g(guid.0), i(a.spell_id), name, school, kind]]);
}

/// `SPELL_CAST_FAILED` (`Casts.cpp`): each failure line the engine logged for my cast, with its
/// text as `failedType`.
fn cast_failed(
    me: Query<&crate::net::Guid, With<crate::net::SelfPlayer>>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let fails = match crate::ui_action::OCTO_CAST_FAIL_LOG.lock() {
        Ok(mut q) => match q.as_mut() {
            Some(q) if !q.is_empty() => std::mem::take(q),
            _ => return,
        },
        Err(_) => return,
    };
    let Ok(guid) = me.single() else { return };
    let sp = spells.as_deref();
    let rows = fails
        .into_iter()
        .map(|(id, text)| {
            let (name, school) = spell(sp, id);
            vec![s("SPELL_CAST_FAILED"), g(guid.0), g(0), i(id), name, school, s(&text)]
        })
        .collect();
    fire(&mut vm, rows);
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
    mut seen: ResMut<AuraSeen>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    let sp = spells.as_deref();
    let mut out = Vec::new();
    for (guid, store) in &units {
        let mut now = [(0u32, 0u8); 48];
        for a in store.0.unit_auras() {
            now[a.slot as usize] = (a.spell_id, a.stacks);
        }
        let Some(was) = seen.0.insert(guid.0, now) else { continue };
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
    fn spells_with(rows: &[(u32, &str, u32, u32)]) -> crate::ui_action::Spells {
        crate::ui_action::Spells {
            catalog: benilla_formats::SpellCatalog::from_displays(
                rows.iter()
                    .map(|&(id, name, attributes, attributes_ex3)| {
                        let d = benilla_formats::SpellDisplay {
                            id,
                            name: name.into(),
                            attributes,
                            attributes_ex3,
                            ..Default::default()
                        };
                        (id, d)
                    })
                    .collect(),
            ),
            ..crate::ui_action::Spells::empty_for_tests()
        }
    }

    #[test]
    fn an_execute_log_names_its_interrupts_drains_extra_attacks_and_summons() {
        use benilla_protocol::messages::{ExecuteLog as X, SpellLogExecute};
        let sp = spells_with(&[(2139, "Counterspell", 0, 0), (133, "Fireball", 0, 0), (9, "Hidden", 0x100, 0)]);
        let none = |_: u32| None;
        let x = SpellLogExecute {
            caster: 1,
            spell_id: 2139,
            effects: vec![
                (68, vec![X::InterruptCast { target: 2, spell_id: 133 }, X::InterruptCast { target: 2, spell_id: 9 }]),
                (8, vec![X::PowerDrain { target: 2, amount: 50, power: 1, multiplier: 0.0 }]),
                (19, vec![X::ExtraAttacks { target: 1, count: 1 }]),
                (28, vec![X::Target { target: 0xF130_0000_0000_0005 }]),
                (76, vec![X::Target { target: 0xF110_0000_0000_0006 }]),
                (111, vec![X::DurabilityDamage { target: 2, item_entry: -1, slot: -1 }]),
            ],
        };
        let rows = execute(&x, Some(&sp), &none);
        let subs: Vec<&str> = rows.iter().map(|r| match &r[0] { V::Str(s) => s.as_str(), _ => "" }).collect();
        assert_eq!(subs, [
            "SPELL_INTERRUPT", "SPELL_DRAIN", "SPELL_EXTRA_ATTACKS", "SPELL_SUMMON", "SPELL_CREATE",
            "SPELL_DURABILITY_DAMAGE_ALL",
        ]);
        assert!(matches!(&rows[0][6..], [V::Int(133), V::Str(n), V::Int(_)] if n == "Fireball"));
        assert!(matches!(rows[1][6..], [V::Int(5), V::Int(1), V::Int(0)]), "rage in tenths: {:?}", rows[1]);
        let hidden = SpellLogExecute { caster: 1, spell_id: 9, effects: x.effects.clone() };
        assert!(execute(&hidden, Some(&sp), &none).is_empty());
    }

    #[test]
    fn an_instakill_takes_the_caster_of_the_newest_cast_that_hit_the_victim() {
        let mut r = RecentCasts::default();
        r.record(10.0, 7, 5, vec![2, 3]);
        r.record(10.2, 8, 5, vec![3]);
        assert_eq!(r.caster_of(10.5, 5, 3), 8);
        assert_eq!(r.caster_of(10.5, 5, 2), 7);
        assert_eq!(r.caster_of(11.5, 5, 2), 0, "past the window");
    }
}
