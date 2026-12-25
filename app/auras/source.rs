//! ClassicAPI's aura caster and duration cache (upstream v1.23.9 `src/aura/Source.cpp`, with
//! `ComboDuration.cpp`, `AreaCaster.cpp`, `JudgementRefresh.cpp` and the Turtle modules that feed
//! it: `src/turtle/DurationMods.cpp`, `StingingNettle.cpp`, `DarkHarvest.cpp`, `Carnage.cpp`,
//! `ComboDuration.cpp`).
//!
//! The descriptor stores only spell ids: who cast an aura, and when it ends on any unit but the
//! player, is seen once, in the cast's `SMSG_SPELL_GO`. Each aura-applying spell-go is remembered
//! per `(target, spell, caster)`, the server's own identity for an aura; the aura watcher's
//! application seats the entry in the descriptor slot it landed in, which is what lets a slot
//! query name the right one of two casters' copies. Best-effort: only casts seen since login, and
//! a miss leaves the caster unknown and the expiration 0.
//!
//! Times are the stamp clock's seconds ([`crate::ui_aura::stamp_clock_at`]), 0 for none.
//! Deviation in storage only: the entries and arm tables are growable lists, not upstream's fixed
//! tables, so the full-table steals (`Claim`'s saturated path, an arm table's "steal the first")
//! have nothing to do here; the tick sweep and the arms' windows reclaim as upstream's do.

use std::collections::HashMap;
use std::sync::Mutex;

use bevy::prelude::*;

use benilla_formats::SpellDisplay;
use benilla_ui::script::octo_mods::classicapi::aura_rules::{
    self as rules, DurationMod, TickCompression, TriggeredApplication, MOD_REDUCE, MOD_REFRESH, MOD_REMOVE, MOD_SET,
};
use benilla_ui::script::ScriptValue as V;

use super::{AuraBook, Ctx, BUFF_COUNT, TOTAL};

/// `kRecentCastCount` / `kRecentCastTtlMs`.
const RECENT_CAST_COUNT: usize = 16;
const RECENT_CAST_TTL: f64 = 1.5;
/// `kEvictGraceMs`.
const EVICT_GRACE: f64 = 2.0;
/// `kSeatWindowMs`.
const SEAT_WINDOW: f64 = 3.0;
/// `kGroupSnapshots` / `kGroupSnapshotTtlMs`.
const GROUP_SNAPSHOTS: usize = 44;
const GROUP_SNAPSHOT_TTL: f64 = 30.0;
/// `kPendingSignalMax` / `kPendingRefreshMax`.
const PENDING_MAX: usize = 32;
/// `kMaxTargets`: the hit list `OnSpellGo` reads.
const MAX_TARGETS: usize = 16;
/// The arm windows: `kPendingModTtlMs`, `kJudgeArmTtlMs`, `kTrigAppArmTtlMs`, `kTrigAuraArmTtlMs`.
const ARM_TTL: f64 = 2.0;
/// `kCaptureTtlMs` (combo points at the cast's send).
const CAPTURE_TTL: f64 = 2.0;
const CAPTURE_COUNT: usize = 8;
/// `kCompressStateMax`.
const COMPRESS_STATES: usize = 16;
/// Carnage's `kWindowMs`.
const CARNAGE_WINDOW: f64 = 0.5;

/// `SPELLMOD_DURATION`.
const SPELLMOD_DURATION: u8 = 1;
const SPELL_EFFECT_SCHOOL_DAMAGE: u32 = 2;
const SPELL_EFFECT_TRIGGER_SPELL: u32 = 64;
/// `SPELL_AURA_ADD_TARGET_TRIGGER`: a talent passive whose holder's affected spells cast
/// `EffectTriggerSpell` on each unit they hit (Improved Scorch 11095 → Fire Vulnerability 22959,
/// Shadow Weaving 15257 → 15258, Frostbite 11071 → 12494).
const SPELL_AURA_ADD_TARGET_TRIGGER: u32 = 109;
const SPELL_EFFECT_APPLY_AURA_ID: u32 = 6;
const SPELL_EFFECT_APPLY_AREA_AURA_PARTY: u32 = 35;
const SPELL_ATTR_EX3_ALWAYS_HIT: u32 = 0x0004_0000;
const SPELLFAMILY_WARLOCK: u32 = 5;
const SPELLFAMILY_DRUID: u32 = 7;
const SPELLFAMILY_HUNTER: u32 = 9;
const SPELLFAMILY_PALADIN: u32 = 10;
const SPELLFAMILY_SHAMAN: u32 = 11;
/// The server's `SPELL_PALADIN_JUDGEMENT`.
const SPELL_JUDGEMENT: u32 = 20271;
const AURA_PERIODIC_DAMAGE: u32 = 3;
const AURA_PERIODIC_LEECH: u32 = 53;

/// What the cache knows of one aura: the caster (0 unknown), the expiration (stamp seconds, 0
/// none or unknown) and the applied duration in ms, caster mods included (0 none).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Attribution {
    pub(crate) caster: u64,
    pub(crate) expiration: f64,
    pub(crate) duration_ms: u32,
}

/// One cached aura, as `Enumerate` returns it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CachedAura {
    pub(crate) spell: u32,
    pub(crate) caster: u64,
    pub(crate) expiration: f64,
    pub(crate) duration_ms: u32,
    /// The descriptor slot the aura was seated in; `None` unbound.
    pub(crate) slot: Option<usize>,
}

/// One aura instance (`Entry`).
#[derive(Clone, Copy, Debug)]
struct Entry {
    target: u64,
    caster: u64,
    spell: u32,
    expiration: f64,
    duration_ms: u32,
    /// The last write: `EvictAbsent`'s grace and the seat window.
    stamp: f64,
    slot: Option<usize>,
    /// `Kind`: harmful, from the slot the aura was seated in; `None` seen only in a spell-go.
    harmful: Option<bool>,
    /// `casterFromArm`: the caster came from a triggered-aura arm, not a spell-go, so the next
    /// application decides it again ([`Source::store_from_application`]).
    caster_from_arm: bool,
}

/// One out-of-range group member's last aura array (`GroupSnapshot`).
#[derive(Clone, Copy)]
struct GroupSnapshot {
    touch: f64,
    ids: [u16; TOTAL],
}

/// `PendingMod`: an idempotent edit armed for an aura its trigger is about to create.
#[derive(Clone, Copy)]
struct PendingMod {
    target: u64,
    caster: u64,
    family: u32,
    mask: u64,
    icon: u32,
    op: i32,
    value_ms: i32,
    until: f64,
}

/// `JudgeArm`.
#[derive(Clone, Copy)]
struct JudgeArm {
    victim: u64,
    caster: u64,
    until: f64,
}

/// `TrigAppArm`: the caster is the player.
#[derive(Clone, Copy)]
struct TrigAppArm {
    victim: u64,
    family: u32,
    mask: u64,
    pct: i32,
    until: f64,
}

/// `TrigAuraArm`.
#[derive(Clone, Copy)]
struct TrigAuraArm {
    victim: u64,
    caster: u64,
    spell: u32,
    until: f64,
}

/// `CompressState`.
#[derive(Clone, Copy)]
struct CompressState {
    target: u64,
    caster: u64,
    spell: u32,
    start: f64,
    anchor: f64,
    last_written: f64,
    /// 0 never.
    last_signal: f64,
    touched: bool,
}

/// `ComboDuration`'s `Capture`.
#[derive(Clone, Copy)]
struct Capture {
    spell: u32,
    points: u8,
    at: f64,
}

/// Carnage's armed Ferocious Bite.
#[derive(Clone, Copy)]
struct CarnageArm {
    target: u64,
    until: f64,
    last_cp: u8,
}

/// The cache.
#[derive(Default)]
pub(crate) struct Source {
    entries: Vec<Entry>,
    /// `g_recentCasts`: the player's aura casts, for the application hooks.
    recent: Vec<(u32, f64)>,
    groups: HashMap<u64, GroupSnapshot>,
    pending_mods: Vec<PendingMod>,
    judge_arms: Vec<JudgeArm>,
    trig_app_arms: Vec<TrigAppArm>,
    trig_aura_arms: Vec<TrigAuraArm>,
    compress: Vec<CompressState>,
    captures: Vec<Capture>,
    carnage: Option<CarnageArm>,
    /// Spell/Cast.cpp's `g_channel.spellID`: the player's channel, for its pushback.
    channel: u32,
    /// `g_pendingSignals`: units whose cached timing changed in place this frame.
    pending_signals: Vec<u64>,
    /// `Instance::NoteUpdated`'s calls, for the book.
    pending_updated: Vec<(u64, usize)>,
    /// `g_pendingRefreshes`.
    pending_refreshes: Vec<(u64, u32, Option<usize>)>,
    /// `g_lastMapId`.
    last_map: Option<u32>,
    /// `Teachers`' cache: an area aura's spell to the spells that teach it.
    teachers: HashMap<u32, Vec<u32>>,
    /// The Turtle modules' one-time registration latch.
    turtle_registered: bool,
}

/// `SpellAppliesAura`: any effect names an aura.
fn applies_aura(d: Option<&SpellDisplay>) -> bool {
    d.is_some_and(|d| d.effect_apply_aura.iter().any(|a| *a != 0))
}

/// `Spell::Lookup::IsFitToFamily`.
fn fit_to_family(d: Option<&SpellDisplay>, family: u32, mask: u64) -> bool {
    d.is_some_and(|d| d.spell_family == family && d.spell_family_flags & mask != 0)
}

/// `AffectedMatchesRaw`: the family, then a flag overlap and/or the icon, a zero half dropped.
fn affected_matches(d: Option<&SpellDisplay>, family: u32, mask: u64, icon: u32) -> bool {
    let Some(d) = d else { return false };
    d.spell_family == family
        && (mask == 0 || d.spell_family_flags & mask != 0)
        && (icon == 0 || d.icon_id == icon)
}

/// `TriggerMatches`.
fn trigger_matches(m: &DurationMod, spell: u32, d: Option<&SpellDisplay>) -> bool {
    if m.trigger_spell != 0 {
        return m.trigger_spell == spell;
    }
    let Some(d) = d else { return false };
    d.spell_family == m.trigger_family && (m.trigger_school < 0 || d.school as i32 == m.trigger_school)
}

/// `IsJudgementSpell`: SPELLFAMILY_PALADIN + SPELL_ATTR_EX3_ALWAYS_HIT.
fn is_judgement(d: Option<&SpellDisplay>) -> bool {
    d.is_some_and(|d| d.spell_family == SPELLFAMILY_PALADIN && d.attributes_ex3 & SPELL_ATTR_EX3_ALWAYS_HIT != 0)
}

/// `HasPeriodicDamageOrLeech`.
fn periodic_damage_or_leech(d: Option<&SpellDisplay>) -> bool {
    d.is_some_and(|d| d.effect_apply_aura.iter().any(|a| *a == AURA_PERIODIC_DAMAGE || *a == AURA_PERIODIC_LEECH))
}

/// The duration a spell's aura is applied for, in ms (`FUN_GET_SPELL_DURATION`): its
/// `SpellDuration` row's base, -1 (permanent) read as none, with the player's `SPELLMOD_DURATION`
/// folded in when the player is the caster. Deviation: the row's per-level term is not added
/// (no 1.12.1 aura a cache entry stands for has one but Resurrection Sickness, which is the
/// player's own and timed by its duration packet).
fn duration_ms(ctx: &Ctx, mods: Option<&crate::spell::SpellModifiers>, d: &SpellDisplay, player: bool) -> u32 {
    let Some(row) = ctx.durations.and_then(|c| c.get(d.duration_index)) else { return 0 };
    let mut ms = row.base_ms;
    if player {
        if let Some(m) = mods {
            ms = m.apply(d, SPELLMOD_DURATION, ms);
        }
    }
    if ms > 0 {
        ms as u32
    } else {
        0
    }
}

/// Turtle's `ComboDuration` dangling resolver: Rip's duration rows the client lacks.
fn dangling_combo_row(spell: u32) -> Option<(i32, i32)> {
    const RIP: [u32; 6] = [1079, 9492, 9493, 9752, 9894, 9896];
    RIP.contains(&spell).then_some((8000, 18000))
}

/// `Guid::IsCreature`: high word 0xF130.
fn is_creature_guid(g: u64) -> bool {
    (g >> 48) == 0xF130
}

impl Source {
    // ── Lookup ───────────────────────────────────────────────────────────────────────────────

    fn find_by_caster(&self, target: u64, spell: u32, caster: u64) -> Option<usize> {
        self.entries.iter().position(|e| e.target == target && e.spell == spell && e.caster == caster)
    }

    fn find_by_slot(&self, target: u64, spell: u32, slot: Option<usize>) -> Option<usize> {
        let slot = slot?;
        self.entries.iter().position(|e| e.target == target && e.spell == spell && e.slot == Some(slot))
    }

    /// `FindOldestUnbound`: the capture an application seats, oldest first, inside the window.
    fn find_oldest_unbound(&self, target: u64, spell: u32, now: f64) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (i, e) in self.entries.iter().enumerate() {
            if e.target != target || e.spell != spell || e.slot.is_some() {
                continue;
            }
            let elapsed = now - e.stamp;
            if elapsed > SEAT_WINDOW {
                continue;
            }
            if best.is_none_or(|(_, b)| elapsed > b) {
                best = Some((i, elapsed));
            }
        }
        best.map(|(i, _)| i)
    }

    /// `FindSole`: the one entry for `(target, spell)`, none for none or several.
    fn find_sole(&self, target: u64, spell: u32) -> Option<usize> {
        let mut found = None;
        for (i, e) in self.entries.iter().enumerate() {
            if e.target != target || e.spell != spell {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some(i);
        }
        found
    }

    /// `FindInstance`: the entry seated in the slot, else the sole one.
    fn find_instance(&self, target: u64, spell: u32, slot: Option<usize>) -> Option<usize> {
        self.find_by_slot(target, spell, slot).or_else(|| self.find_sole(target, spell))
    }

    // ── Writes ───────────────────────────────────────────────────────────────────────────────

    fn remember_player_cast(&mut self, spell: u32, now: f64) {
        if let Some(r) = self.recent.iter_mut().find(|r| r.0 == spell) {
            r.1 = now;
            return;
        }
        if self.recent.len() >= RECENT_CAST_COUNT {
            self.recent.remove(0);
        }
        self.recent.push((spell, now));
    }

    fn was_recent_player_cast(&self, spell: u32, now: f64) -> bool {
        spell != 0 && self.recent.iter().any(|r| r.0 == spell && now - r.1 <= RECENT_CAST_TTL)
    }

    /// `StoreFromCast`: the spell-go's caster and caster-modified timing.
    #[allow(clippy::too_many_arguments)]
    fn store_from_cast(&mut self, ctx: &Ctx, target: u64, spell: u32, caster: u64, expiration: f64, duration_ms: u32, now: f64) {
        if target == 0 || spell == 0 {
            return;
        }
        let mut at = self.find_by_caster(target, spell, caster);
        if at.is_none() {
            at = self.find_sole(target, spell).filter(|&i| self.entries[i].caster == 0);
        }
        let i = match at {
            Some(i) => {
                let e = &mut self.entries[i];
                e.stamp = now;
                e.caster = caster;
                e.caster_from_arm = false;
                e.expiration = expiration;
                e.duration_ms = duration_ms;
                let e = *e;
                self.signal_entry_refreshed(&e);
                i
            }
            None => {
                self.entries.push(Entry {
                    target,
                    caster,
                    spell,
                    expiration,
                    duration_ms,
                    stamp: now,
                    slot: None,
                    harmful: None,
                    caster_from_arm: false,
                });
                self.entries.len() - 1
            }
        };
        self.consume_pending_mods(ctx, i, now);
    }

    /// `StoreFromApplication`: a slot, a polarity and base timing, never over the timing a
    /// spell-go owns.
    #[allow(clippy::too_many_arguments)]
    fn store_from_application(
        &mut self,
        ctx: &Ctx,
        target: u64,
        spell: u32,
        caster: u64,
        expiration: f64,
        duration_ms: u32,
        slot: Option<usize>,
        harmful: Option<bool>,
        caster_from_arm: bool,
        now: f64,
    ) {
        if target == 0 || spell == 0 {
            return;
        }
        let slot = slot.filter(|s| *s < TOTAL);
        let mut at = self.find_by_slot(target, spell, slot);
        if at.is_none() {
            at = self.find_oldest_unbound(target, spell, now);
        }
        if at.is_none() && slot.is_none() {
            at = self.find_sole(target, spell);
        }
        let Some(i) = at else {
            self.entries.push(Entry { target, caster, spell, expiration, duration_ms, stamp: now, slot, harmful, caster_from_arm });
            let i = self.entries.len() - 1;
            self.consume_pending_mods(ctx, i, now);
            return;
        };
        {
            let e = &mut self.entries[i];
            e.stamp = now;
            if slot.is_some() {
                e.slot = slot;
            }
            if harmful.is_some() {
                e.harmful = harmful;
            }
        }
        // An armed server edit is the newer truth, and adopts the entry.
        let Some(i) = self.consume_pending_mods(ctx, i, now) else { return };
        // A spell-go owns the entry, its caster and talented timing; an arm's caster does not: the
        // server keeps one holder of such an aura per target, so another caster's proc replaces
        // ours in the same slot and the client sees only a stack change.
        let e = &mut self.entries[i];
        if e.caster != 0 && !e.caster_from_arm {
            return;
        }
        if caster != 0 || e.caster_from_arm {
            e.caster = caster;
        }
        e.caster_from_arm = caster_from_arm;
        e.expiration = expiration;
        e.duration_ms = duration_ms;
    }

    /// `Evict`: the instance that vacated `slot`.
    fn evict(&mut self, target: u64, spell: u32, slot: Option<usize>) {
        if target == 0 || spell == 0 {
            return;
        }
        if let Some(i) = self.find_instance(target, spell, slot) {
            self.entries.swap_remove(i);
        }
    }

    /// `FlushAll`: a map change.
    fn flush_all(&mut self) {
        self.entries.clear();
        self.groups.clear();
        self.compress.clear();
    }

    // ── Duration modifiers ───────────────────────────────────────────────────────────────────

    /// `ApplyModOp` on entry `i`; the entry's index after, `None` when it was dropped.
    fn apply_mod_op(&mut self, i: usize, op: i32, value_ms: i32, now: f64) -> Option<usize> {
        match op {
            MOD_REFRESH => {
                let e = &mut self.entries[i];
                if e.duration_ms > 0 {
                    e.expiration = now + f64::from(e.duration_ms) * 0.001;
                    let e = *e;
                    self.signal_entry_refreshed(&e);
                }
            }
            MOD_SET => {
                let e = &mut self.entries[i];
                e.duration_ms = value_ms.max(0) as u32;
                e.expiration = now + f64::from(value_ms) * 0.001;
                let e = *e;
                self.signal_entry_refreshed(&e);
            }
            MOD_REDUCE => {
                let e = self.entries[i];
                if e.expiration != 0.0 {
                    let cut = f64::from(value_ms) * 0.001;
                    if (e.expiration - now).max(0.0) > cut {
                        self.entries[i].expiration -= cut;
                        let e = self.entries[i];
                        self.signal_entry_changed(&e);
                    } else {
                        self.entries.swap_remove(i);
                        return None;
                    }
                }
            }
            MOD_REMOVE => {
                self.entries.swap_remove(i);
                return None;
            }
            _ => {}
        }
        Some(i)
    }

    /// `ArmPendingMod`: a re-arm of the same rule on the same target refreshes it in place.
    fn arm_pending_mod(&mut self, target: u64, caster: u64, m: &DurationMod, now: f64) {
        let arm = PendingMod {
            target,
            caster,
            family: m.affected_family,
            mask: m.affected_mask,
            icon: m.affected_icon,
            op: m.op,
            value_ms: m.value_ms,
            until: now + ARM_TTL,
        };
        self.pending_mods.retain(|p| now < p.until);
        if let Some(p) = self
            .pending_mods
            .iter_mut()
            .find(|p| p.target == target && p.family == m.affected_family && p.mask == m.affected_mask && p.icon == m.affected_icon)
        {
            *p = arm;
        } else {
            self.pending_mods.push(arm);
        }
    }

    /// `ConsumePendingMods` on entry `i`; the entry's index after, `None` when dropped.
    fn consume_pending_mods(&mut self, ctx: &Ctx, i: usize, now: f64) -> Option<usize> {
        let e = self.entries[i];
        let hit = self.pending_mods.iter().position(|p| {
            p.target == e.target
                && now < p.until
                && (e.caster == 0 || e.caster == p.caster)
                && affected_matches(ctx.record(e.spell), p.family, p.mask, p.icon)
        });
        let Some(k) = hit else { return Some(i) };
        let p = self.pending_mods.remove(k);
        if self.entries[i].caster == 0 {
            self.entries[i].caster = p.caster;
        }
        self.apply_mod_op(i, p.op, p.value_ms, now)
    }

    /// `ApplyDurationModifiers`: a trigger's edit on the caster's own matching aura on each hit
    /// target, and the idempotent ones armed for an aura still to come.
    fn apply_duration_modifiers(
        &mut self,
        ctx: &Ctx,
        knows: &dyn Fn(u32) -> bool,
        spell: u32,
        caster: u64,
        targets: &[u64],
        now: f64,
    ) {
        if spell == 0 || caster == 0 || targets.is_empty() {
            return;
        }
        let mods: Vec<DurationMod> = rules::DURATION_MODS.lock().map(|m| m.clone()).unwrap_or_default();
        let trigger = ctx.record(spell);
        let live = |m: &&DurationMod| m.gate_spell == 0 || knows(m.gate_spell);
        for m in mods.iter().filter(live).filter(|m| trigger_matches(m, spell, trigger)) {
            for &t in targets {
                let hit = self.entries.iter().position(|e| {
                    e.target == t
                        && (e.caster == 0 || e.caster == caster)
                        && affected_matches(ctx.record(e.spell), m.affected_family, m.affected_mask, m.affected_icon)
                });
                if let Some(i) = hit {
                    if self.entries[i].caster == 0 {
                        self.entries[i].caster = caster;
                    }
                    self.apply_mod_op(i, m.op, m.value_ms, now);
                }
                if m.op == MOD_REFRESH || m.op == MOD_SET {
                    self.arm_pending_mod(t, caster, m, now);
                }
            }
        }
    }

    /// `RefreshDurationByFamily`: the caster's aura matching the selector back to its applied
    /// duration; the spell refreshed, 0 for none.
    fn refresh_duration_by_family(&mut self, ctx: &Ctx, unit: u64, family: u32, mask: u64, icon: u32, caster: u64, now: f64) -> u32 {
        if unit == 0 || (mask == 0 && icon == 0) || caster == 0 {
            return 0;
        }
        let hit = self.entries.iter().position(|e| {
            e.target == unit
                && (e.caster == 0 || e.caster == caster)
                && affected_matches(ctx.record(e.spell), family, mask, icon)
                && e.duration_ms != 0
        });
        let Some(i) = hit else { return 0 };
        let e = &mut self.entries[i];
        if e.caster == 0 {
            e.caster = caster;
        }
        e.expiration = now + f64::from(e.duration_ms) * 0.001;
        e.stamp = now;
        let e = *e;
        self.signal_entry_refreshed(&e);
        e.spell
    }

    /// `RestampPlayerChannel`: the channel's pushback on every hit target's aura of it.
    fn restamp_player_channel(&mut self, me: u64, spell: u32, remaining_ms: u32, now: f64) {
        if spell == 0 || remaining_ms == 0 || me == 0 {
            return;
        }
        let mut changed = Vec::new();
        for e in self.entries.iter_mut().filter(|e| e.caster == me && e.spell == spell) {
            e.expiration = now + f64::from(remaining_ms) * 0.001;
            e.stamp = now;
            changed.push(*e);
        }
        for e in changed {
            self.signal_entry_changed(&e);
        }
    }

    // ── Tick-speed compression ───────────────────────────────────────────────────────────────

    /// `CompressTarget`: the caster's matching periodic auras on the target drain `pct`% faster,
    /// anchored where compression began.
    fn compress_target(&mut self, ctx: &Ctx, c: &TickCompression, target: u64, caster: u64, now: f64) {
        for i in 0..self.entries.len() {
            let e = self.entries[i];
            if e.target != target || e.caster != caster || e.expiration == 0.0 {
                continue;
            }
            let d = ctx.record(e.spell);
            if !affected_matches(d, c.affected_family, c.affected_mask, 0) || !periodic_damage_or_leech(d) {
                continue;
            }
            let k = match self.compress.iter().position(|s| s.target == target && s.caster == caster && s.spell == e.spell) {
                Some(k) => {
                    let s = &mut self.compress[k];
                    if e.expiration != s.last_written {
                        s.start = now;
                        s.anchor = e.expiration;
                    }
                    k
                }
                None => {
                    if self.compress.len() >= COMPRESS_STATES {
                        continue;
                    }
                    self.compress.push(CompressState {
                        target,
                        caster,
                        spell: e.spell,
                        start: now,
                        anchor: e.expiration,
                        last_written: e.expiration,
                        last_signal: 0.0,
                        touched: false,
                    });
                    self.compress.len() - 1
                }
            };
            let s = &mut self.compress[k];
            s.touched = true;
            let cut = (now - s.start) * f64::from(c.pct) / 100.0;
            let expiration = s.anchor - cut;
            s.last_written = expiration;
            let nudge = s.last_signal == 0.0 || now - s.last_signal >= 1.0;
            if nudge {
                s.last_signal = now;
            }
            self.entries[i].expiration = expiration;
            if nudge {
                let e = self.entries[i];
                self.signal_entry_changed(&e);
            }
        }
    }

    /// `ApplyTickCompressions`.
    fn apply_tick_compressions(&mut self, ctx: &Ctx, now: f64) {
        let rules: Vec<TickCompression> = rules::TICK_COMPRESSIONS.lock().map(|r| r.clone()).unwrap_or_default();
        if rules.is_empty() {
            return;
        }
        for s in &mut self.compress {
            s.touched = false;
        }
        for c in &rules {
            let triggers: Vec<(u64, u64)> = self
                .entries
                .iter()
                .filter(|t| t.caster != 0 && (t.expiration == 0.0 || now < t.expiration))
                .filter(|t| fit_to_family(ctx.record(t.spell), c.trigger_family, c.trigger_mask))
                .map(|t| (t.target, t.caster))
                .collect();
            for (target, caster) in triggers {
                self.compress_target(ctx, c, target, caster, now);
            }
        }
        let gone: Vec<u64> = self.compress.iter().filter(|s| !s.touched).map(|s| s.target).collect();
        self.compress.retain(|s| s.touched);
        for g in gone {
            self.signal_aura_changed(g);
        }
    }

    // ── Judgements ───────────────────────────────────────────────────────────────────────────

    fn arm_judgement(&mut self, victim: u64, caster: u64, now: f64) {
        self.judge_arms.retain(|a| now < a.until);
        let arm = JudgeArm { victim, caster, until: now + ARM_TTL };
        match self.judge_arms.iter_mut().find(|a| a.victim == victim && a.caster == caster) {
            Some(a) => *a = arm,
            None => self.judge_arms.push(arm),
        }
    }

    fn consume_judgement(&mut self, victim: u64, now: f64) -> u64 {
        let Some(k) = self.judge_arms.iter().position(|a| a.victim == victim && victim != 0 && now < a.until) else {
            return 0;
        };
        self.judge_arms.remove(k).caster
    }

    /// `RefreshJudgementsImpl`: the attacker's judgement debuffs on the unit back to their own
    /// duration; `adopt` lets the Judgement cast claim a caster-less one.
    fn refresh_judgements(&mut self, ctx: &Ctx, unit: u64, attacker: u64, adopt: bool, now: f64) -> usize {
        if unit == 0 || attacker == 0 {
            return 0;
        }
        let mut refreshed = Vec::new();
        for e in &mut self.entries {
            if e.target != unit || !(e.caster == attacker || (adopt && e.caster == 0)) {
                continue;
            }
            if e.duration_ms == 0 || !is_judgement(ctx.record(e.spell)) {
                continue;
            }
            if e.caster == 0 {
                e.caster = attacker;
            }
            e.expiration = now + f64::from(e.duration_ms) * 0.001;
            e.stamp = now;
            refreshed.push(*e);
        }
        let n = refreshed.len();
        for e in refreshed {
            self.signal_entry_refreshed(&e);
        }
        n
    }

    // ── Triggered applications and auras ─────────────────────────────────────────────────────

    /// `RefreshTriggeredExisting`: the server's re-add over the player's existing matching aura,
    /// keeping the longer remaining.
    #[allow(clippy::too_many_arguments)]
    fn refresh_triggered_existing(
        &mut self,
        ctx: &Ctx,
        mods: Option<&crate::spell::SpellModifiers>,
        me: u64,
        victim: u64,
        r: &TriggeredApplication,
        now: f64,
    ) {
        for i in 0..self.entries.len() {
            let e = self.entries[i];
            if e.target != victim {
                continue;
            }
            let mine = e.caster == me;
            if !mine && e.caster != 0 {
                continue;
            }
            let d = ctx.record(e.spell);
            if !fit_to_family(d, r.affected_family, r.affected_mask) {
                continue;
            }
            let base = d.map_or(0, |d| duration_ms(ctx, mods, d, true));
            if base == 0 {
                continue;
            }
            let new_ms = (base * r.duration_pct as u32 / 100).max(1);
            if mine && e.expiration != 0.0 && (e.expiration - now).max(0.0) * 1000.0 > f64::from(new_ms) {
                continue;
            }
            let e = &mut self.entries[i];
            e.caster = me;
            e.duration_ms = new_ms;
            e.expiration = now + f64::from(new_ms) * 0.001;
            e.stamp = now;
            let e = *e;
            self.signal_entry_refreshed(&e);
            break;
        }
    }

    /// `ArmTriggeredApplications`: the first live rule for a player trigger arms its target.
    #[allow(clippy::too_many_arguments)]
    fn arm_triggered_applications(
        &mut self,
        ctx: &Ctx,
        mods: Option<&crate::spell::SpellModifiers>,
        knows: &dyn Fn(u32) -> bool,
        victim: u64,
        spell: u32,
        now: f64,
    ) {
        let rules: Vec<TriggeredApplication> = rules::TRIGGERED_APPLICATIONS.lock().map(|r| r.clone()).unwrap_or_default();
        let trigger = ctx.record(spell);
        for r in &rules {
            let hit = if r.trigger_spell != 0 {
                r.trigger_spell == spell
            } else {
                fit_to_family(trigger, r.trigger_family, r.trigger_mask)
            };
            if !hit || (r.gate_spell != 0 && !knows(r.gate_spell)) {
                continue;
            }
            self.refresh_triggered_existing(ctx, mods, ctx.me, victim, r, now);
            self.trig_app_arms.retain(|a| now < a.until);
            let arm = TrigAppArm { victim, family: r.affected_family, mask: r.affected_mask, pct: r.duration_pct, until: now + ARM_TTL };
            match self
                .trig_app_arms
                .iter_mut()
                .find(|a| a.victim == victim && a.family == r.affected_family && a.mask == r.affected_mask)
            {
                Some(a) => *a = arm,
                None => self.trig_app_arms.push(arm),
            }
            return;
        }
    }

    /// `ConsumeTriggeredApplication`: the armed percent for an application, 0 for none.
    fn consume_triggered_application(&mut self, victim: u64, d: Option<&SpellDisplay>, now: f64) -> i32 {
        if victim == 0 || d.is_none() {
            return 0;
        }
        let Some(k) = self
            .trig_app_arms
            .iter()
            .position(|a| a.victim == victim && now < a.until && fit_to_family(d, a.family, a.mask))
        else {
            return 0;
        };
        self.trig_app_arms.remove(k).pct
    }

    fn arm_triggered_aura(&mut self, victim: u64, spell: u32, caster: u64, now: f64) {
        self.trig_aura_arms.retain(|a| now < a.until);
        let arm = TrigAuraArm { victim, caster, spell, until: now + ARM_TTL };
        match self.trig_aura_arms.iter_mut().find(|a| a.victim == victim && a.spell == spell && a.caster == caster) {
            Some(a) => *a = arm,
            None => self.trig_aura_arms.push(arm),
        }
    }

    fn consume_triggered_aura(&mut self, victim: u64, spell: u32, now: f64) -> u64 {
        if victim == 0 {
            return 0;
        }
        let Some(k) = self.trig_aura_arms.iter().position(|a| a.victim == victim && a.spell == spell && now < a.until) else {
            return 0;
        };
        self.trig_aura_arms.remove(k).caster
    }

    // ── Combo points ─────────────────────────────────────────────────────────────────────────

    /// `RememberCapture`.
    fn remember_capture(&mut self, spell: u32, points: u8, now: f64) {
        if let Some(c) = self.captures.iter_mut().find(|c| c.spell == spell) {
            c.points = points;
            c.at = now;
            return;
        }
        if self.captures.len() >= CAPTURE_COUNT {
            self.captures.remove(0);
        }
        self.captures.push(Capture { spell, points, at: now });
    }

    /// `ConsumeCapturedCP`.
    fn consume_captured_cp(&mut self, spell: u32, now: f64) -> u8 {
        let Some(k) = self.captures.iter().position(|c| c.spell == spell) else { return 0 };
        let c = self.captures.remove(k);
        if c.points == 0 || now - c.at >= CAPTURE_TTL {
            return 0;
        }
        c.points
    }

    /// `TryComboScaledMs`: a finisher's duration from the points its send spent, 0 for none.
    fn combo_scaled_ms(&mut self, ctx: &Ctx, mods: Option<&crate::spell::SpellModifiers>, d: &SpellDisplay, now: f64) -> u32 {
        let cp = i32::from(self.consume_captured_cp(d.id, now));
        if cp <= 0 || cp > 5 {
            return 0;
        }
        let over = rules::COMBO_OVERRIDES.lock().ok().and_then(|o| o.iter().find(|o| o.spell == d.id).copied());
        let (base, max) = if let Some(o) = over {
            (o.base_ms, o.max_ms)
        } else if let Some(row) = ctx.durations.and_then(|c| c.get(d.duration_index)) {
            (row.base_ms, row.max_ms)
        } else if d.duration_index != 0 {
            let Some(r) = dangling_combo_row(d.id) else { return 0 };
            r
        } else {
            return 0;
        };
        if base < 0 || max <= 0 || base == max {
            return 0;
        }
        let ms = base + (max - base) * cp / 5;
        if ms <= 0 {
            return 0;
        }
        let ms = mods.map_or(ms as f32, |m| m.apply_float(d, SPELLMOD_DURATION, ms as f32)) as i32;
        ms.max(0) as u32
    }

    // ── Signals ──────────────────────────────────────────────────────────────────────────────

    fn signal_aura_changed(&mut self, guid: u64) {
        if guid != 0 && !self.pending_signals.contains(&guid) && self.pending_signals.len() < PENDING_MAX {
            self.pending_signals.push(guid);
        }
    }

    /// `SignalEntryChanged`: the instance updated for the delta, and the unit's `UNIT_AURA`.
    fn signal_entry_changed(&mut self, e: &Entry) {
        if let Some(s) = e.slot {
            self.pending_updated.push((e.target, s));
        }
        self.signal_aura_changed(e.target);
    }

    /// `SignalEntryRefreshed`.
    fn signal_entry_refreshed(&mut self, e: &Entry) {
        self.signal_entry_changed(e);
        self.signal_refreshed(e.target, e.spell, e.slot);
    }

    /// `SignalRefreshed`.
    pub(crate) fn signal_refreshed(&mut self, guid: u64, spell: u32, slot: Option<usize>) {
        if guid == 0 || spell == 0 {
            return;
        }
        if let Some(p) = self.pending_refreshes.iter_mut().find(|p| p.0 == guid && p.1 == spell) {
            if p.2.is_none() {
                p.2 = slot;
            }
            return;
        }
        if self.pending_refreshes.len() < PENDING_MAX {
            self.pending_refreshes.push((guid, spell, slot));
        }
    }

    /// The frame's refreshes, taken (`FlushRefreshes`' input): for the combat log's
    /// `SPELL_AURA_REFRESH`, which reads them once it is fed by this cache.
    #[allow(dead_code)]
    pub(crate) fn take_refreshes(&mut self) -> Vec<(u64, u32, Option<usize>)> {
        std::mem::take(&mut self.pending_refreshes)
    }

    // ── Reads ────────────────────────────────────────────────────────────────────────────────

    /// `Get`: the instance in `slot`, else the unit's sole entry for the spell.
    pub(crate) fn get(&self, guid: u64, spell: u32, slot: Option<usize>, _now: f64) -> Option<Attribution> {
        if guid == 0 || spell == 0 {
            return None;
        }
        let e = &self.entries[self.find_instance(guid, spell, slot)?];
        Some(Attribution { caster: e.caster, expiration: e.expiration, duration_ms: e.duration_ms })
    }

    /// `CastersForSlots`.
    pub(crate) fn casters_for_slots(&self, guid: u64, spells: &[u32; TOTAL], _now: f64) -> [u64; TOTAL] {
        let mut out = [0u64; TOTAL];
        if guid == 0 {
            return out;
        }
        let mut seated: [Option<u64>; TOTAL] = [None; TOTAL];
        let mut sole = [0u64; TOTAL];
        let mut count = [0u32; TOTAL];
        for e in self.entries.iter().filter(|e| e.target == guid) {
            if let Some(s) = e.slot.filter(|s| *s < TOTAL && spells[*s] == e.spell) {
                if seated[s].is_none() {
                    seated[s] = Some(e.caster);
                }
            }
            for s in 0..TOTAL {
                if spells[s] == e.spell {
                    sole[s] = e.caster;
                    count[s] += 1;
                }
            }
        }
        for s in 0..TOTAL {
            if spells[s] == 0 {
                continue;
            }
            if let Some(c) = seated[s] {
                out[s] = c;
            } else if count[s] == 1 {
                out[s] = sole[s];
            }
        }
        out
    }

    /// `EvictAbsent`: entries the unit's descriptor contradicts, unless it is all empty; a bound
    /// entry against its own slot, an unbound one against the whole array; a fresh capture spared.
    pub(crate) fn evict_absent(&mut self, guid: u64, spells: &[u32; TOTAL], now: f64) {
        if guid == 0 || spells.iter().all(|s| *s == 0) {
            return;
        }
        self.entries.retain(|e| {
            if e.target != guid || now - e.stamp < EVICT_GRACE {
                return true;
            }
            match e.slot {
                Some(s) => spells[s] == e.spell,
                None => spells.contains(&e.spell),
            }
        });
    }

    /// `Enumerate`: the unit's unexpired entries of one polarity.
    pub(crate) fn enumerate(&self, guid: u64, harmful: bool, now: f64) -> Vec<CachedAura> {
        if guid == 0 {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|e| e.target == guid && e.harmful == Some(harmful))
            .filter(|e| e.expiration == 0.0 || now < e.expiration)
            .map(|e| CachedAura {
                spell: e.spell,
                caster: e.caster,
                expiration: e.expiration,
                duration_ms: e.duration_ms,
                slot: e.slot,
            })
            .collect()
    }

    /// `ObserveGroupAuras`: an out-of-range member's aura that newly appears is stamped with its
    /// base duration from now; the first sight is a baseline.
    pub(crate) fn observe_group_auras(&mut self, guid: u64, arr: &[u16; TOTAL], ctx: &Ctx, now: f64) {
        if guid == 0 {
            return;
        }
        let Some(snap) = self.groups.get(&guid).copied() else {
            if self.groups.len() >= GROUP_SNAPSHOTS {
                if let Some(old) = self.groups.iter().min_by(|a, b| a.1.touch.total_cmp(&b.1.touch)).map(|(g, _)| *g) {
                    self.groups.remove(&old);
                }
            }
            self.groups.insert(guid, GroupSnapshot { touch: now, ids: *arr });
            return;
        };
        for (slot, &id) in arr.iter().enumerate() {
            if id == 0 || snap.ids.contains(&id) {
                continue;
            }
            // `StampGroupGuess`.
            let Some(d) = ctx.record(u32::from(id)) else { continue };
            if !applies_aura(Some(d)) {
                continue;
            }
            let base = duration_ms(ctx, None, d, false);
            if base == 0 {
                continue;
            }
            let expiration = now + f64::from(base) * 0.001;
            self.store_from_application(ctx, guid, u32::from(id), 0, expiration, base, None, Some(slot >= BUFF_COUNT), false, now);
        }
        self.groups.insert(guid, GroupSnapshot { touch: now, ids: *arr });
    }
}

// ── The systems ──────────────────────────────────────────────────────────────────────────────

/// The player's `CMSG_CAST_SPELL` sends, as the writer's thread saw them go
/// (`Spell::CastPacket::Sent`), for the frame's drain.
static SENT_CASTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The writer's observer: `CMSG_CAST_SPELL`'s spell id, its body's first dword.
fn on_sent(opcode: u16, body: &[u8]) {
    if opcode != benilla_protocol::messages::opcode::CMSG_CAST_SPELL || body.len() < 4 {
        return;
    }
    let spell = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
    if let Ok(mut q) = SENT_CASTS.lock() {
        q.push(spell);
    }
}

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    let _ = benilla_protocol::world::OCTO_SENT.set(on_sent);
    app.net_handler(K::SpellGo, spell_go)
        .net_handler(K::ObjectUpdateEnd, aura_watch)
        .net_handler(K::Worldport, worldport)
        .net_handler(K::AttackerState, attacker_state)
        .net_handler(K::ChannelStart, channel)
        .net_handler(K::ChannelUpdate, channel)
        .add_systems(
            Update,
            (drain_sent, world_tick, fire_aura_signals.run_if(crate::ui_script::ingame_ui_up)).chain(),
        );
}

/// What the cache's handlers read besides the book.
#[derive(bevy::ecs::system::SystemParam)]
struct Env<'w, 's> {
    book: Res<'w, AuraBook>,
    spells: Option<Res<'w, crate::ui_action::Spells>>,
    actions: Option<Res<'w, crate::ui_action::PlayerActions>>,
    mods: Option<Res<'w, crate::spell::SpellModifiers>>,
    skill_lines: Option<Res<'w, crate::ui_spellbook::SkillLines>>,
    group: Option<Res<'w, crate::ui_party::GroupState>>,
    me: Res<'w, crate::net::SelfGuid>,
    objects: crate::net::Objects<'w, 's>,
    places: Query<'w, 's, &'static GlobalTransform>,
    step: Option<Res<'w, benilla_world::frame_pace::FrameStep>>,
}

impl Env<'_, '_> {
    fn now(&self) -> f64 {
        self.step.as_deref().map_or(0.0, |s| s.elapsed_secs_f64())
    }

    fn with<R>(&self, f: impl FnOnce(&mut super::BookState, &Ctx, &Self) -> R) -> Option<R> {
        let owner_of = |g: u64| super::owner(&self.objects, g);
        let me = self.objects.player_fields();
        let ctx = Ctx {
            catalog: self.spells.as_deref().map(|s| &s.catalog),
            durations: self.spells.as_deref().map(|s| &s.durations),
            raid: crate::ui_aura::RaidFilter { book: self.actions.as_deref(), pet: None },
            vision: me.map(|f| f.player_aura_vision()),
            me: self.me.0.unwrap_or(0),
            pet: me.and_then(|f| f.unit_pet_guid()).unwrap_or(0),
            owner_of: &owner_of,
        };
        let mut book = self.book.0.lock().ok()?;
        Some(f(&mut book, &ctx, self))
    }

    /// `Spell::Known::IsKnown`: the player's spellbook.
    fn knows(&self, spell: u32) -> bool {
        self.actions.as_deref().is_some_and(|a| a.spells.contains(&spell))
    }

    /// `Totem::Owner::OfTotem`: a creature created by a totem-drop spell names its owner.
    fn totem_owner(&self, ctx: &Ctx, guid: u64) -> u64 {
        if !is_creature_guid(guid) {
            return 0;
        }
        let Some(store) = self.objects.store(guid) else { return 0 };
        let summon = store.0.unit_created_by_spell().unwrap_or(0);
        let totem = summon != 0 && ctx.record(summon).is_some_and(|d| d.effects.iter().any(|e| (87..=90).contains(e)));
        if !totem {
            return 0;
        }
        store.0.unit_owner(benilla_protocol::OwnerFallback::CreatedBy).unwrap_or(0)
    }

    /// `Data::FindSlotBySpellName(unit, name, nullptr) >= 0`: a visible aura of that name.
    fn carries(&self, ctx: &Ctx, guid: u64, name: &str) -> bool {
        let Some(store) = self.objects.store(guid) else { return false };
        let d = super::Desc::of(store);
        (0..TOTAL).any(|s| super::populated(ctx, &d, s) && ctx.record(d.spell[s]).is_some_and(|r| r.name == name))
    }

    fn place(&self, guid: u64) -> Option<Vec3> {
        self.places.get(self.objects.entity(guid)?).ok().map(|t| t.translation())
    }

    /// `AreaCaster::OfPartyAura`: the visible unit that carries a party area aura names its
    /// caster: the target's own totem, else the nearest totem's owner, else the player when the
    /// target is the player or a party member and the player knows and carries it, else the
    /// nearest other player whose class can learn it and who carries it.
    fn area_caster(&self, src: &mut Source, ctx: &Ctx, target: u64, spell: u32) -> u64 {
        let Some(d) = ctx.record(spell) else { return 0 };
        if !d.effects.contains(&SPELL_EFFECT_APPLY_AREA_AURA_PARTY) || d.name.is_empty() {
            return 0;
        }
        let Some(target_at) = self.place(target) else { return 0 };
        let teachers = src
            .teachers
            .entry(spell)
            .or_insert_with(|| {
                let (Some(catalog), Some(lines)) = (ctx.catalog, self.skill_lines.as_deref()) else { return Vec::new() };
                catalog
                    .iter()
                    .filter(|(id, s)| (*id == spell || s.name == d.name) && lines.catalog.first_line(*id).is_some())
                    .map(|(id, _)| id)
                    .collect()
            })
            .clone();
        let me = ctx.me;
        #[derive(Default)]
        struct Best {
            caster: u64,
            dist: f32,
            own: bool,
        }
        let offer = |b: &mut Best, candidate: u64, at: Option<Vec3>| {
            if b.own {
                return;
            }
            if candidate == target {
                b.caster = candidate;
                b.own = true;
                return;
            }
            let Some(at) = at else { return };
            let dist = at.distance_squared(target_at);
            if b.caster == 0 || dist < b.dist {
                b.caster = candidate;
                b.dist = dist;
            }
        };
        let (mut totems, mut players) = (Best::default(), Best::default());
        for (guid, _, fields) in self.objects.iter() {
            let caster = if is_creature_guid(guid) {
                self.totem_owner(ctx, guid)
            } else if super::is_player_guid(guid) && guid != me && !teachers.is_empty() {
                guid
            } else {
                0
            };
            if caster == 0 {
                continue;
            }
            let totem = caster != guid;
            if !totem {
                let (race, class) = (fields.unit_race().unwrap_or(0), fields.unit_class().unwrap_or(0));
                let learns = self
                    .skill_lines
                    .as_deref()
                    .is_some_and(|l| teachers.iter().any(|&s| l.catalog.ability(s, race, class).is_some()));
                if !learns {
                    continue;
                }
            }
            if !self.carries(ctx, guid, &d.name) {
                continue;
            }
            offer(if totem { &mut totems } else { &mut players }, caster, self.place(guid));
            if totems.own {
                break;
            }
        }
        if totems.caster != 0 {
            return totems.caster;
        }
        let in_party = target == me || self.group.as_deref().is_some_and(|g| g.party_slots().any(|m| m.guid == target));
        if in_party && teachers.iter().any(|&s| self.knows(s)) && self.carries(ctx, me, &d.name) {
            return me;
        }
        players.caster
    }
}

/// `HandleSpellGo`'s cache half.
fn spell_go(In(ev): In<benilla_protocol::SessionEvent>, w: Env) {
    let benilla_protocol::SessionEvent::SpellGo { caster, spell_id, hits, .. } = ev else { return };
    if caster == 0 || spell_id == 0 {
        return;
    }
    drain_sent_into(&w);
    let now = w.now();
    w.with(|book, ctx, w| {
        let src = &mut book.source;
        let targets: Vec<u64> = hits.iter().copied().take(MAX_TARGETS).collect();
        let mods = w.mods.as_deref();
        // Server-side duration edits the client is never told about.
        src.apply_duration_modifiers(ctx, &|s: u32| w.knows(s), spell_id, caster, &targets, now);
        // Judgement: refresh-with-adoption for a re-judge, and arm the fresh debuff.
        if spell_id == SPELL_JUDGEMENT {
            for &t in &targets {
                src.refresh_judgements(ctx, t, caster, true, now);
                src.arm_judgement(t, caster, now);
            }
        }
        let d = ctx.record(spell_id);
        if caster == ctx.me && !rules::TRIGGERED_APPLICATIONS.lock().map(|r| r.is_empty()).unwrap_or(true) {
            let knows = |s: u32| w.knows(s);
            for &t in &targets {
                src.arm_triggered_applications(ctx, mods, &knows, t, spell_id, now);
            }
        }
        // Target-trigger talents (Improved Scorch → Fire Vulnerability): the player's hit units
        // may get the talent's aura, cast with no spell-go. Before the aura gate: Scorch applies
        // no aura of its own.
        if caster == ctx.me {
            arm_target_triggers(src, ctx, w, d, &targets, now);
        }
        // The units the cast's auras land on: the hit list, or the caster itself.
        let aura_targets = if targets.is_empty() { vec![caster] } else { targets };
        // A totem's aura is its owner's.
        let owner = w.totem_owner(ctx, caster);
        let aura_caster = if owner != 0 { owner } else { caster };
        // `ApplyTriggeredAuras`.
        if let Some(d) = d {
            let by_player = aura_caster == ctx.me;
            for i in 0..3 {
                let aura = d.effect_trigger_spell[i];
                if d.effects[i] != SPELL_EFFECT_TRIGGER_SPELL || aura == 0 || aura == spell_id {
                    continue;
                }
                let Some(ad) = ctx.record(aura) else { continue };
                if !applies_aura(Some(ad)) {
                    continue;
                }
                let ms = cast_duration_ms(src, ctx, mods, ad, by_player, now);
                let expiration = if ms > 0 { now + f64::from(ms) * 0.001 } else { 0.0 };
                for &t in &aura_targets {
                    src.arm_triggered_aura(t, aura, aura_caster, now);
                    let listed = w.objects.store(t).is_some_and(|s| s.0.unit_aura_ids().any(|id| id == aura));
                    if src.find_by_caster(t, aura, aura_caster).is_some() && listed {
                        src.store_from_cast(ctx, t, aura, aura_caster, expiration, ms, now);
                    }
                }
            }
        }
        if !applies_aura(d) {
            return;
        }
        let d = d.expect("applies");
        let by_player = aura_caster == ctx.me;
        let ms = cast_duration_ms(src, ctx, mods, d, by_player, now);
        let expiration = if ms > 0 { now + f64::from(ms) * 0.001 } else { 0.0 };
        if by_player {
            src.remember_player_cast(spell_id, now);
        }
        for t in aura_targets {
            src.store_from_cast(ctx, t, spell_id, aura_caster, expiration, ms, now);
        }
    });
}

/// `ArmTargetTriggers`: the server's `Spell::HandleAddTargetTriggerAuras` walk for the local
/// player's cast. Each known talent effect 109 whose family matches the cast and whose affect mask
/// (`EffectItemType`, the server's `GetSpellAffectMask` fallback) overlaps the cast's family flags
/// arms the hit units; the application that follows consumes the arm and names the player. The
/// chance roll is the server's: an arm only says the aura may come.
///
/// At a 100% effect (Improved Scorch 3/3, Shadow Weaving 5/5) there is no roll, so a hit
/// refreshes the player's bound copy to full duration (`RefreshCertainTrigger`): at max stacks no
/// packet carries that refresh, and no arm is left, so a replacing caster's copy cannot take it.
fn arm_target_triggers(src: &mut Source, ctx: &Ctx, w: &Env, cast: Option<&SpellDisplay>, targets: &[u64], now: f64) {
    if cast.is_none() || targets.is_empty() {
        return;
    }
    let Some(actions) = w.actions.as_deref() else { return };
    for &known in &actions.spells {
        let Some(talent) = ctx.record(known) else { continue };
        for i in 0..3 {
            let aura = talent.effect_trigger_spell[i];
            if talent.effects[i] != SPELL_EFFECT_APPLY_AURA_ID
                || talent.effect_apply_aura[i] != SPELL_AURA_ADD_TARGET_TRIGGER
                || aura == 0
            {
                continue;
            }
            if !fit_to_family(cast, talent.spell_family, u64::from(talent.effect_item_type[i])) {
                continue;
            }
            let Some(ad) = ctx.record(aura) else { continue };
            if !applies_aura(Some(ad)) {
                continue;
            }
            // `TriggerChance`: BasePoints + BaseDice for a rank with no die roll.
            let certain = talent.effect_die_sides[i] <= 1
                && talent.effect_base_points[i].saturating_add(talent.effect_base_dice[i]) >= 100;
            for &t in targets {
                let at_max = certain && refresh_certain_trigger(src, ctx, w, t, aura, ad, now);
                if !at_max {
                    src.arm_triggered_aura(t, aura, ctx.me, now);
                }
            }
        }
    }
}

/// `RefreshCertainTrigger`: the player's bound copy on `victim` back to full duration; true when
/// it is at max stacks (or does not stack), where no packet follows.
fn refresh_certain_trigger(src: &mut Source, ctx: &Ctx, w: &Env, victim: u64, aura: u32, ad: &SpellDisplay, now: f64) -> bool {
    let Some(i) = src.find_by_caster(victim, aura, ctx.me) else { return false };
    let Some(slot) = src.entries[i].slot else { return false };
    let Some(live) = w.objects.store(victim).map(super::Desc::of) else { return false };
    if live.spell[slot] != aura {
        return false;
    }
    let ms = duration_ms(ctx, w.mods.as_deref(), ad, true);
    if ms == 0 {
        return false;
    }
    let e = &mut src.entries[i];
    e.duration_ms = ms;
    e.expiration = now + f64::from(ms) * 0.001;
    e.stamp = now;
    let e = *e;
    src.signal_entry_refreshed(&e);
    ad.stack_amount <= 1 || u32::from(live.stacks[slot]) >= ad.stack_amount
}

/// `CastDurationMs`: a finisher's combo-scaled duration, else the base path.
fn cast_duration_ms(src: &mut Source, ctx: &Ctx, mods: Option<&crate::spell::SpellModifiers>, d: &SpellDisplay, player: bool, now: f64) -> u32 {
    let combo = if player { src.combo_scaled_ms(ctx, mods, d, now) } else { 0 };
    if combo != 0 {
        combo
    } else {
        duration_ms(ctx, mods, d, player)
    }
}

/// The engine's aura handlers as the aura watcher `0x604d00` and the applications watcher
/// `0x604ea0` call them (`OnAuraRemoved`, `OnAuraAdded`, `OnAuraStacksChanged`): removals, then
/// adds by ascending slot, then the stack bytes.
fn aura_watch(
    In(ev): In<benilla_protocol::SessionEvent>,
    w: Env,
    mut calls: MessageReader<crate::net::AuraFieldsChanged>,
    mut edges: MessageReader<crate::net::FieldChanged>,
) {
    if !matches!(ev, benilla_protocol::SessionEvent::ObjectUpdateEnd) {
        return;
    }
    use benilla_protocol::field::FIELD_UNIT_AURAAPPLICATIONS;
    let calls: Vec<_> = calls.read().copied().collect();
    let stacks: Vec<_> = edges
        .read()
        .filter(|e| e.unit_array_slot(FIELD_UNIT_AURAAPPLICATIONS, (TOTAL / 4) as u16).is_some())
        .copied()
        .collect();
    if calls.is_empty() && stacks.is_empty() {
        return;
    }
    let now = w.now();
    w.with(|book, ctx, w| {
        for call in &calls {
            let held = |span: &[u32; crate::net::AURA_WATCH_SPAN], slot: usize| {
                let nibble = (span[TOTAL + slot / 8] >> ((slot % 8) * 4)) & 0xe;
                (span[slot] != 0 && nibble != 0).then_some(span[slot])
            };
            // The fields as this block left them, for the instance table's per-slot sync; the
            // stack bytes as they stand (the applications watcher runs on its own fields).
            let live = w.objects.store(call.guid).map(super::Desc::of);
            let at = live.map(|live| {
                let mut d = live;
                for slot in 0..TOTAL {
                    d.spell[slot] = call.new[slot];
                    d.nibble[slot] = ((call.new[TOTAL + slot / 8] >> ((slot % 8) * 4)) & 0xf) as u8;
                }
                d
            });
            let instance = |book: &mut super::BookState, slot: usize| {
                if let (Some(live), Some(at)) = (&live, &at) {
                    book.on_aura_change(ctx, call.guid, call.entity, live, at, slot);
                }
            };
            for slot in 0..TOTAL {
                let Some(old) = held(&call.old, slot) else { continue };
                if held(&call.new, slot) != Some(old) {
                    instance(book, slot);
                    book.source.evict(call.guid, old, Some(slot));
                }
            }
            for slot in 0..TOTAL {
                let Some(new) = held(&call.new, slot) else { continue };
                if held(&call.old, slot) != Some(new) {
                    stamp_application(&mut book.source, ctx, w, call.guid, new, slot, now);
                    instance(book, slot);
                }
            }
        }
        for e in &stacks {
            let word = usize::from(e.index - FIELD_UNIT_AURAAPPLICATIONS);
            let live = w.objects.store(e.guid).map(super::Desc::of);
            for byte in 0..4 {
                if (e.old >> (byte * 8)) as u8 == (e.new >> (byte * 8)) as u8 {
                    continue;
                }
                let slot = word * 4 + byte;
                let spell = live.map_or(0, |d| d.spell[slot]);
                stamp_application(&mut book.source, ctx, w, e.guid, spell, slot, now);
                if let Some(live) = &live {
                    book.on_aura_change(ctx, e.guid, e.entity, live, live, slot);
                }
            }
        }
    });
}

/// `StampApplication`: the slot and polarity, and the caster and timing the application can be
/// attributed by: a triggered application's arm, a triggered aura's arm, the player's recent
/// cast, a judgement's arm, a party area aura's carrier; else the base, caster unknown.
fn stamp_application(src: &mut Source, ctx: &Ctx, w: &Env, guid: u64, spell: u32, slot: usize, now: f64) {
    if spell == 0 || guid == 0 {
        return;
    }
    let d = ctx.record(spell);
    if !applies_aura(d) {
        return;
    }
    let d = d.expect("applies");
    let mods = w.mods.as_deref();
    let mut caster = 0;
    let mut ms = 0;
    let pct = src.consume_triggered_application(guid, Some(d), now);
    if pct != 0 {
        let player_base = duration_ms(ctx, mods, d, true);
        if player_base > 0 {
            caster = ctx.me;
            ms = (player_base * pct as u32 / 100).max(1);
        }
    }
    let mut caster_from_arm = false;
    if caster == 0 {
        caster = src.consume_triggered_aura(guid, spell, now);
        caster_from_arm = caster != 0;
        if caster != 0 {
            ms = duration_ms(ctx, mods, d, caster == ctx.me);
        }
    }
    if caster == 0 {
        let by_player = src.was_recent_player_cast(spell, now);
        ms = duration_ms(ctx, mods, d, by_player);
        caster = if by_player { ctx.me } else { 0 };
        if caster == 0 && is_judgement(Some(d)) {
            caster = src.consume_judgement(guid, now);
        }
    }
    if caster == 0 {
        caster = w.area_caster(src, ctx, guid, spell);
        if caster != 0 {
            ms = duration_ms(ctx, mods, d, caster == ctx.me);
        }
    }
    let expiration = if ms > 0 { now + f64::from(ms) * 0.001 } else { 0.0 };
    let harmful = w.objects.store(guid).map_or(slot >= BUFF_COUNT, |s| super::is_slot_harmful(&super::Desc::of(s), slot));
    src.store_from_application(ctx, guid, spell, caster, expiration, ms, Some(slot), Some(harmful), caster_from_arm, now);
}

/// `JudgementRefresh`: a white swing that dealt damage refreshes the attacker's judgements.
fn attacker_state(In(ev): In<benilla_protocol::SessionEvent>, w: Env) {
    let benilla_protocol::SessionEvent::AttackerState(s) = ev else { return };
    if s.damage == 0 || s.attacker == 0 || s.victim == 0 {
        return;
    }
    let now = w.now();
    w.with(|book, ctx, _| book.source.refresh_judgements(ctx, s.victim, s.attacker, false, now));
}

/// Spell/Cast.cpp's channel tracking: the channel's spell, and its pushback on the targets.
fn channel(In(ev): In<benilla_protocol::SessionEvent>, w: Env) {
    let now = w.now();
    w.with(|book, _, _| {
        let src = &mut book.source;
        match ev {
            benilla_protocol::SessionEvent::ChannelStart { spell_id, .. } => src.channel = spell_id,
            benilla_protocol::SessionEvent::ChannelUpdate { remaining_ms } => {
                if src.channel == 0 {
                    return;
                }
                if remaining_ms == 0 {
                    src.channel = 0;
                } else {
                    let (me, spell) = (w.me.0.unwrap_or(0), src.channel);
                    src.restamp_player_channel(me, spell, remaining_ms, now);
                }
            }
            _ => {}
        }
    });
}

/// `OnWorldTick`'s map half: a map change flushes the cache.
fn worldport(In(ev): In<benilla_protocol::SessionEvent>, book: Res<AuraBook>) {
    let benilla_protocol::SessionEvent::Worldport { map_id, .. } = ev else { return };
    let Ok(mut b) = book.0.lock() else { return };
    let src = &mut b.source;
    if src.last_map.is_some_and(|m| m != map_id) {
        src.flush_all();
    }
    src.last_map = Some(map_id);
}

/// The sends of the frame: combo points captured for the finisher (`ComboDuration::OnSend`), and
/// Carnage's Ferocious Bite armed.
fn drain_sent(w: Env) {
    drain_sent_into(&w);
}

fn drain_sent_into(w: &Env) {
    let sent: Vec<u32> = SENT_CASTS.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
    if sent.is_empty() {
        return;
    }
    let now = w.now();
    let me = w.objects.player_fields();
    let (points, target) = me.map_or((0, 0), |f| (f.player_combo_points().unwrap_or(0), f.player_combo_target()));
    let turtle = super::TURTLE.load(std::sync::atomic::Ordering::Relaxed);
    w.with(|book, ctx, _| {
        let src = &mut book.source;
        for spell in sent {
            src.remember_capture(spell, points, now);
            // Carnage's `IsFerociousBite`: the druid Rip-flag family with a school-damage effect.
            let bite = fit_to_family(ctx.record(spell), SPELLFAMILY_DRUID, CARNAGE_RIP_FLAG)
                && ctx.record(spell).is_some_and(|d| d.effects.contains(&SPELL_EFFECT_SCHOOL_DAMAGE));
            if turtle && bite {
                src.carnage = Some(CarnageArm { target, until: now + CARNAGE_WINDOW, last_cp: points });
            }
        }
    });
}

const CARNAGE_RIP_FLAG: u64 = 0x80_0000;
const CARNAGE_RIP_ICON: u32 = 108;
const CARNAGE_RAKE_FLAG: u64 = 0x1000;
const CARNAGE_RAKE_ICON: u32 = 494;

/// `OnWorldTick`: the Turtle rules registered once, Carnage's watch, the tick compressions, the
/// elapsed entries no descriptor in view still lists dropped, stale group snapshots forgotten,
/// then the frame's signals: the instances updated, and `UNIT_AURA` for the units whose cached
/// timing moved.
fn world_tick(w: Env) {
    tick(&w);
}

/// `FlushAuraSignals`' broadcast: `UNIT_AURA` through every token naming a unit whose cached
/// timing moved, with the interface up.
fn fire_aura_signals(mut vm: crate::script_calls::VmWith<Res<'static, AuraBook>>) {
    let signals = vm.own().0.lock().map(|mut b| std::mem::take(&mut b.source.pending_signals)).unwrap_or_default();
    if signals.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for guid in signals {
            for token in script.unit_tokens_of(guid) {
                script.fire_event("UNIT_AURA", vec![V::Str(token)]);
            }
            script.octo_guid_event("UNIT_AURA", guid, &[]);
        }
    });
}

fn tick(w: &Env) {
    let now = w.now();
    let turtle = super::TURTLE.load(std::sync::atomic::Ordering::Relaxed);
    let cp = w.objects.player_fields().map(|f| f.player_combo_points().unwrap_or(0));
    w.with(|book, ctx, w| {
        {
            let src = &mut book.source;
            if turtle && !src.turtle_registered {
                register_turtle_rules(ctx);
                src.turtle_registered = true;
            }
            // Carnage: Ferocious Bite's spend refunding a point refreshes Rip and Rake.
            if let Some(arm) = src.carnage {
                if now >= arm.until {
                    src.carnage = None;
                } else if let Some(cp) = cp.filter(|cp| *cp != arm.last_cp) {
                    src.carnage = Some(CarnageArm { last_cp: cp, ..arm });
                    if cp > 0 {
                        let me = ctx.me;
                        src.refresh_duration_by_family(ctx, arm.target, SPELLFAMILY_DRUID, CARNAGE_RIP_FLAG, CARNAGE_RIP_ICON, me, now);
                        src.refresh_duration_by_family(ctx, arm.target, SPELLFAMILY_DRUID, CARNAGE_RAKE_FLAG, CARNAGE_RAKE_ICON, me, now);
                        src.carnage = None;
                    }
                }
            }
            src.apply_tick_compressions(ctx, now);
            let lists = |guid: u64, spell: u32| w.objects.store(guid).is_some_and(|s| s.0.unit_aura_ids().any(|id| id == spell));
            src.entries.retain(|e| e.expiration == 0.0 || now < e.expiration || lists(e.target, e.spell));
            src.groups.retain(|_, s| now - s.touch <= GROUP_SNAPSHOT_TTL);
        }
        let updated = std::mem::take(&mut book.source.pending_updated);
        for (guid, slot) in updated {
            book.note_updated(guid, slot);
        }
    });
}

/// The Turtle modules' rules (`DurationMods`, `StingingNettle`, `DarkHarvest`), once Turtle is
/// detected.
fn register_turtle_rules(ctx: &Ctx) {
    // DurationMods: Conflagrate shaves 3s off Immolate, Molten Blast refreshes Flame Shock,
    // Bestial Wrath sets Scent of Blood to its own duration.
    const IMMOLATE: u64 = 0x4;
    const FLAME_SHOCK: u64 = 0x1000_0000;
    for id in [17962, 18930, 18931, 18932] {
        rules::add_duration_mod(id, SPELLFAMILY_WARLOCK, IMMOLATE, 0, MOD_REDUCE, 3000);
    }
    for id in [36916, 36917, 36918, 36919, 36920, 36921] {
        rules::add_duration_mod(id, SPELLFAMILY_SHAMAN, FLAME_SHOCK, 0, MOD_REFRESH, 0);
    }
    const BESTIAL_WRATH: u32 = 19574;
    const SCENT_OF_BLOOD_ICON: u32 = 2245;
    let wrath_ms = ctx
        .record(BESTIAL_WRATH)
        .map(|d| duration_ms(ctx, None, d, false) as i32)
        .filter(|ms| *ms > 0)
        .unwrap_or(18000);
    rules::add_duration_mod(BESTIAL_WRATH, SPELLFAMILY_HUNTER, 0, SCENT_OF_BLOOD_ICON, MOD_SET, wrath_ms);

    // StingingNettle: Mongoose Bite and the fire-trap effects apply Serpent Sting at the talent
    // rank's percent; the higher rank first.
    const SERPENT_STING: u64 = 0x4000;
    const FIRE_TRAP_EFFECT: u64 = 0x4;
    const NETTLE_R1: u32 = 51579;
    const NETTLE_R2: u32 = 51580;
    let pct = |rank: u32, fallback: i32| {
        ctx.record(rank).map(|d| d.effect_base_points[0] + 1).filter(|p| *p > 0).unwrap_or(fallback)
    };
    let (pct_r2, pct_r1) = (pct(NETTLE_R2, 40), pct(NETTLE_R1, 20));
    for (gate, p) in [(NETTLE_R2, pct_r2), (NETTLE_R1, pct_r1)] {
        rules::register_triggered_application(TriggeredApplication {
            trigger_spell: 0,
            trigger_family: SPELLFAMILY_HUNTER,
            trigger_mask: FIRE_TRAP_EFFECT,
            gate_spell: gate,
            affected_family: SPELLFAMILY_HUNTER,
            affected_mask: SERPENT_STING,
            duration_pct: p,
        });
    }
    for id in [1495, 14269, 14270, 14271] {
        for (gate, p) in [(NETTLE_R2, pct_r2), (NETTLE_R1, pct_r1)] {
            rules::register_triggered_application(TriggeredApplication {
                trigger_spell: id,
                trigger_family: 0,
                trigger_mask: 0,
                gate_spell: gate,
                affected_family: SPELLFAMILY_HUNTER,
                affected_mask: SERPENT_STING,
                duration_pct: p,
            });
        }
    }

    // DarkHarvest: the channel drains the warlock's affliction dots its percent faster.
    const DARK_HARVEST: u64 = 0x40_0000_0000;
    const AFFLICTION: u64 = 0x2 | 0x8 | 0x400 | 0x4000 | 0x1_0000_0000 | 0x2_0000_0000;
    const DARK_HARVEST_R1: u32 = 52550;
    let harvest = ctx.record(DARK_HARVEST_R1).map(|d| d.effect_base_points[1] + 1).filter(|p| *p < 0).map_or(30, |p| -p);
    rules::add_tick_compression(TickCompression {
        trigger_family: SPELLFAMILY_WARLOCK,
        trigger_mask: DARK_HARVEST,
        affected_family: SPELLFAMILY_WARLOCK,
        affected_mask: AFFLICTION,
        pct: harvest,
    });
}
