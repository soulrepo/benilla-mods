//! ClassicAPI's aura book (upstream v1.23.9 `src/aura/Data.cpp` and `Instance.cpp`, with the
//! caster cache of `Source.cpp` in [`source`]): it answers every `C_UnitAuras` getter at the call
//! ([`AurasNow`]), off the unit's descriptor as it stands, the player's duration packets, the
//! out-of-range group record and the caster cache.
//!
//! Slots are absolute 0..47. Polarity is the slot range on a stock server and the flag nibble on
//! a Turtle-lineage one, which spills debuffs into the buff range (`is_slot_harmful`); OctoWoW's
//! glue strings mark it as Turtle-lineage, as upstream's `Turtle::Detected` reads them.

pub(crate) mod source;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use benilla_formats::{SpellCatalog, SpellDisplay};
use benilla_ui::script::octo_mods::classicapi::auras::{
    AuraOut, AuraReq, AurasLive, AurasNow, CasterMode, Match,
};

use crate::net::{ObjectStore, Objects};

use self::source::{Attribution, CachedAura, Source};

pub(crate) const BUFF_COUNT: usize = 32;
pub(crate) const TOTAL: usize = 48;

/// `UNIT_AURA_VISIBLE_MASK`: the nibble bits the engine's visibility gate reads.
const VISIBLE_MASK: u8 = 0x0E;
const FLAG_CANCELABLE: u8 = 0x01;
const FLAG_HELPFUL: u8 = 0x04;
const FLAG_HARMFUL: u8 = 0x08;

/// `OPAQUE_STRIDE` and the opaque slot id kinds.
const STRIDE: i64 = 0x100;
const OPAQUE_CACHE_HELPFUL: i64 = STRIDE;
const OPAQUE_CACHE_HARMFUL: i64 = 2 * STRIDE;
const OPAQUE_GROUP: i64 = 3 * STRIDE;
const OPAQUE_GROUP_CACHE_HELPFUL: i64 = 4 * STRIDE;
const OPAQUE_GROUP_CACHE_HARMFUL: i64 = 5 * STRIDE;

const SPELL_ATTR_PASSIVE: u32 = 0x40;
const SPELL_ATTR_CANT_CANCEL: u32 = 0x8000_0000;
const SPELL_ATTR_EX_CHANNELED_1: u32 = 0x4;
const SPELL_ATTR_EX_CHANNELED: u32 = 0x4 | 0x40;
const SPELL_EFFECT_APPLY_AURA: u32 = 6;
const SPELL_EFFECT_PERSISTENT_AREA_AURA: u32 = 27;
const SPELL_EFFECT_APPLY_AREA_AURA_PARTY: u32 = 35;
const SPELL_EFFECT_DISPEL: u32 = 38;
const TARGET_UNIT: u32 = 25;
const TARGET_UNIT_ENEMY: u32 = 6;

// ── Turtle detection ─────────────────────────────────────────────────────────────────────────

/// `Turtle::Detected`: latched once the glue VM shows Turtle's `TURTLE_*` string globals (clones
/// keep the names; OctoWoW's `GlueStrings.lua` has them).
pub(crate) static TURTLE: AtomicBool = AtomicBool::new(false);
/// Latched once a nibble proves the flags are not polarity on this server.
static NIBBLE_CONTRADICTED: AtomicBool = AtomicBool::new(false);

/// `Turtle::Probe`: once per VM, glue or in-game, the marker globals.
fn probe_turtle(script: Option<NonSend<benilla_ui::script::UiScript>>, mut seen: Local<Option<bool>>) {
    if TURTLE.load(Ordering::Relaxed) {
        return;
    }
    let Some(script) = script else {
        *seen = None;
        return;
    };
    let glue = matches!(script.vm_kind(), benilla_ui::script::VmKind::Glue);
    if *seen == Some(glue) {
        return;
    }
    *seen = Some(glue);
    let found = script
        .eval::<bool>(
            "return type(AUTH_TURTLE_WEBSITE) == 'string' or type(TURTLE_ARMORY) == 'string' \
             or type(TURTLE_KNOWLEDGE_DATABASE) == 'string' or type(TURTLE_WOW_VERSION) == 'string'",
        )
        .unwrap_or(false);
    if found {
        TURTLE.store(true, Ordering::Relaxed);
    }
}

// ── A unit's aura fields ─────────────────────────────────────────────────────────────────────

/// One unit's `UNIT_FIELD_AURA`, `AURAFLAGS` and `AURAAPPLICATIONS`, as read now.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Desc {
    pub(crate) spell: [u32; TOTAL],
    pub(crate) nibble: [u8; TOTAL],
    /// The display stack count (wire byte + 1), 0 for a slot the engine reads as empty.
    pub(crate) stacks: [u8; TOTAL],
}

impl Desc {
    pub(crate) fn of(store: &ObjectStore) -> Self {
        let mut d = Desc { spell: [0; TOTAL], nibble: [0; TOTAL], stacks: [0; TOTAL] };
        for (slot, id) in store.0.unit_aura_ids().enumerate().take(TOTAL) {
            d.spell[slot] = id;
        }
        for a in store.0.unit_auras() {
            let s = usize::from(a.slot);
            if s < TOTAL {
                d.nibble[s] = a.flags;
                d.stacks[s] = a.stacks;
            }
        }
        d
    }
}

/// Every nibble Turtle's SetAuraFlag can write for an occupied slot.
fn is_turtle_polarity_nibble(n: u8) -> bool {
    n == FLAG_HELPFUL || n == FLAG_HELPFUL | FLAG_CANCELABLE || n == FLAG_HARMFUL
}

/// `IsSlotHarmful`: the slot range, or on Turtle the nibble, with its fail-safe.
fn is_slot_harmful(d: &Desc, slot: usize) -> bool {
    if !TURTLE.load(Ordering::Relaxed) || NIBBLE_CONTRADICTED.load(Ordering::Relaxed) {
        return slot >= BUFF_COUNT;
    }
    let n = d.nibble[slot];
    if n != 0 && !is_turtle_polarity_nibble(n) {
        NIBBLE_CONTRADICTED.store(true, Ordering::Relaxed);
        return slot >= BUFF_COUNT;
    }
    n & FLAG_HARMFUL != 0
}

// ── The spell side ───────────────────────────────────────────────────────────────────────────

/// The book's view of the spells and of what the player and pet know, as of the call.
pub(crate) struct Ctx<'a> {
    pub(crate) catalog: Option<&'a SpellCatalog>,
    pub(crate) durations: Option<&'a benilla_formats::SpellDurationCatalog>,
    raid: crate::ui_aura::RaidFilter<'a>,
    /// The active player's `PLAYER_FIELD_BYTES2` byte 1, `None` with no active player.
    vision: Option<u8>,
    pub(crate) me: u64,
    pet: u64,
    /// A unit's owner (charmer, else creator), by guid.
    owner_of: &'a dyn Fn(u64) -> Option<u64>,
}

impl<'a> Ctx<'a> {
    fn record(&self, spell: u32) -> Option<&'a SpellDisplay> {
        self.catalog?.get(spell)
    }

    /// `IsVisible` (`FUN_SPELL_IS_VISIBLE_AURA`, `IsAuraDisplayable 0x519860`): a record, not a
    /// never-display or tracking spell, and the vision test.
    pub(crate) fn is_visible(&self, spell: u32) -> bool {
        self.record(spell).is_some()
            && crate::ui_aura::shown_in_aura_ui(self.catalog, spell)
            && !crate::ui_aura::vision_hides(self.catalog, spell, self.vision)
    }

    /// `PlayerOrPetKnowsSpell`.
    fn knows(&self, spell: u32) -> bool {
        self.raid.book.is_some_and(|b| b.spells.contains(&spell)) || self.raid.in_pet_book(self.catalog, spell)
    }

    /// `CanApplyAura`.
    fn can_apply(&self, spell: u32) -> bool {
        let Some(d) = self.record(spell) else { return false };
        self.knows(spell)
            && d.effects.iter().any(|e| {
                matches!(*e, SPELL_EFFECT_APPLY_AURA | SPELL_EFFECT_PERSISTENT_AREA_AURA | SPELL_EFFECT_APPLY_AREA_AURA_PARTY)
            })
    }

    /// `IsRaidAura`: a helpful aura the player can cast on others, a harmful one the player can
    /// dispel.
    fn is_raid(&self, spell: u32, harmful: bool) -> bool {
        // `keeps` reads polarity off the slot half it is given.
        self.raid.keeps(self.catalog, if harmful { BUFF_COUNT as u8 } else { 0 }, spell)
    }

    /// `IsDispellable`: Magic, Curse, Disease or Poison.
    fn is_dispellable(&self, spell: u32) -> bool {
        self.record(spell).is_some_and(|d| (1..=4).contains(&d.dispel))
    }

    /// `Spell::CrowdControl::IsCrowdControl`.
    fn is_cc(&self, spell: u32) -> bool {
        self.record(spell)
            .is_some_and(|d| d.effect_apply_aura.iter().any(|a| matches!(*a, 2 | 6 | 12 | 7 | 5 | 60 | 27 | 25 | 26 | 67 | 33)))
    }

    /// `Spell::IsSelfBuff`: every effect targets the caster alone.
    pub(crate) fn is_self_buff(&self, spell: u32) -> bool {
        let Some(d) = self.record(spell) else { return false };
        let self_only = |t: u32| t == 0 || t == 1;
        let mut saw = false;
        for i in 0..3 {
            if d.effects[i] == 0 {
                continue;
            }
            saw = true;
            if !self_only(d.effect_implicit_target_a[i]) || !self_only(d.effect_implicit_target_b[i]) {
                return false;
            }
        }
        saw
    }

    /// `SpellCancelable`: a helpful aura without `SPELL_ATTR_CANT_CANCEL`.
    fn spell_cancelable(&self, spell: u32, harmful: bool) -> bool {
        !harmful && self.record(spell).is_some_and(|d| d.attributes & SPELL_ATTR_CANT_CANCEL == 0)
    }

    /// `IsPlayerOwnedCaster`: the player, the pet, or a unit whose charmer-or-creator is the
    /// player.
    pub(crate) fn is_player_owned(&self, caster: u64) -> bool {
        if caster == 0 {
            return false;
        }
        if caster == self.me {
            return true;
        }
        if self.pet != 0 && caster == self.pet {
            return true;
        }
        if is_player_guid(caster) {
            return false;
        }
        self.me != 0
            && (self.owner_of)(caster) == Some(self.me)
    }

    /// `KnowledgeKey`: the pet guid and the spellbook's size.
    fn knowledge_key(&self) -> u64 {
        let book = self.raid.book.map_or(0, |b| b.spells.len() as u64);
        self.pet ^ (book << 32)
    }

    /// `OffensiveDispelMask`: the dispel types a spell the player or pet knows removes from an
    /// enemy.
    fn offensive_dispel_mask(&self, cache: &mut (u64, u32)) -> u32 {
        let key = self.knowledge_key();
        if cache.0 == key {
            return cache.1;
        }
        let mut mask = 0u32;
        let mut add = |spell: u32| {
            let Some(d) = self.record(spell) else { return };
            for i in 0..3 {
                if d.effects[i] != SPELL_EFFECT_DISPEL {
                    continue;
                }
                let target = d.effect_implicit_target_a[i];
                let ty = d.effect_misc_value[i];
                if (target == TARGET_UNIT_ENEMY || target == TARGET_UNIT) && ty > 0 && ty < 32 {
                    mask |= 1 << ty;
                }
            }
        };
        if let Some(book) = self.raid.book {
            for &s in &book.spells {
                add(s);
            }
        }
        if let Some(pet) = self.raid.pet.filter(|p| p.has_bar()) {
            for e in pet.spells.spells.iter() {
                let s = e.action();
                if self.raid.in_pet_book(self.catalog, s) {
                    add(s);
                }
            }
        }
        *cache = (key, mask);
        mask
    }
}

fn owner(objects: &Objects, guid: u64) -> Option<u64> {
    objects.store(guid)?.0.unit_owner(benilla_protocol::OwnerFallback::CreatedBy)
}

/// `Guid::IsPlayer`: high word 0x0000, guid not 0.
pub(crate) fn is_player_guid(g: u64) -> bool {
    g != 0 && (g >> 48) == 0
}

/// `Guid::IsPet`: high word 0xF140.
fn is_pet_guid(g: u64) -> bool {
    (g >> 48) == 0xF140
}

// ── The book ─────────────────────────────────────────────────────────────────────────────────

/// One unit's instance record (`Aura::Instance::Tracked`).
struct Tracked {
    object: Entity,
    d: Desc,
    id: [u32; TOTAL],
    full: bool,
    added: Vec<u32>,
    updated: Vec<u32>,
    removed: Vec<u32>,
}

/// One unit's cached walk groups (`SortedUnit`).
struct SortedUnit {
    knowledge: u64,
    spell: [u32; TOTAL],
    can_apply: [bool; TOTAL],
    rank: [u8; TOTAL],
}

/// The book's state, behind one lock: the getters' reads and the systems' writes.
pub(crate) struct BookState {
    units: HashMap<u64, Tracked>,
    next_id: u32,
    recording: bool,
    sorted: HashMap<u64, SortedUnit>,
    /// `g_playerDurationMs` and `g_playerDurationRemainingOnly`.
    player_ms: [u32; TOTAL],
    player_remaining_only: [bool; TOTAL],
    dispel_cache: (u64, u32),
    /// The player's aura cache records as (slot, spell, flags), mirrored by [`mirror_player_cache`]:
    /// the host's reads cannot hold the cache, which systems that lend the host write.
    player_records: Vec<(u8, u32, u8)>,
    pub(crate) source: Source,
}

impl Default for BookState {
    fn default() -> Self {
        BookState {
            units: HashMap::new(),
            next_id: 0,
            recording: false,
            sorted: HashMap::new(),
            player_ms: [0; TOTAL],
            player_remaining_only: [false; TOTAL],
            dispel_cache: (u64::MAX, 0),
            player_records: Vec::new(),
            source: Source::default(),
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct AuraBook(pub(crate) Mutex<BookState>);

impl BookState {
    fn new_id(&mut self) -> u32 {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

fn populated(ctx: &Ctx, d: &Desc, slot: usize) -> bool {
    d.spell[slot] != 0 && d.nibble[slot] & VISIBLE_MASK != 0 && ctx.is_visible(d.spell[slot])
}

// ── Aura::Instance ───────────────────────────────────────────────────────────────────────────

impl BookState {
    fn note_added(t: &mut Tracked, rec: bool, id: u32) {
        if rec && !t.full {
            t.added.push(id);
        }
    }
    fn note_changed(t: &mut Tracked, rec: bool, id: u32) {
        if rec && !t.full && !t.added.contains(&id) && !t.updated.contains(&id) {
            t.updated.push(id);
        }
    }
    fn note_removed(t: &mut Tracked, rec: bool, id: u32) {
        if !rec || t.full {
            return;
        }
        if let Some(i) = t.added.iter().position(|x| *x == id) {
            t.added.remove(i);
            return;
        }
        t.updated.retain(|x| *x != id);
        t.removed.push(id);
    }

    fn seed(&mut self, ctx: &Ctx, guid: u64, object: Entity, d: &Desc, full: bool) {
        let rec = self.recording;
        let mut id = [0u32; TOTAL];
        for (slot, v) in id.iter_mut().enumerate() {
            if populated(ctx, d, slot) {
                *v = self.new_id();
            }
        }
        self.units.insert(
            guid,
            Tracked { object, d: *d, id, full: full && rec, added: Vec::new(), updated: Vec::new(), removed: Vec::new() },
        );
    }

    /// `SyncSlot`: a new spell, or a visibility change, ends the old instance and starts a new
    /// one; the same visible aura with new flags or stacks is the same instance, updated.
    fn sync_slot(&mut self, ctx: &Ctx, guid: u64, d: &Desc, slot: usize) {
        let rec = self.recording;
        let visible = populated(ctx, d, slot);
        let Some(t) = self.units.get(&guid) else { return };
        let same = d.spell[slot] == t.d.spell[slot] && d.nibble[slot] == t.d.nibble[slot];
        let keep = visible && d.spell[slot] == t.d.spell[slot] && t.id[slot] != 0;
        let new = (!same && !keep && visible).then(|| self.new_id());
        let t = self.units.get_mut(&guid).expect("tracked");
        if same {
            if d.stacks[slot] != t.d.stacks[slot] {
                t.d.stacks[slot] = d.stacks[slot];
                if t.id[slot] != 0 {
                    let id = t.id[slot];
                    Self::note_changed(t, rec, id);
                }
            }
            return;
        }
        if keep {
            let id = t.id[slot];
            Self::note_changed(t, rec, id);
        } else {
            if t.id[slot] != 0 {
                let id = t.id[slot];
                Self::note_removed(t, rec, id);
            }
            t.id[slot] = new.unwrap_or(0);
            if t.id[slot] != 0 {
                let id = t.id[slot];
                Self::note_added(t, rec, id);
            }
        }
        t.d.spell[slot] = d.spell[slot];
        t.d.nibble[slot] = d.nibble[slot];
        t.d.stacks[slot] = d.stacks[slot];
    }

    fn sync_all(&mut self, ctx: &Ctx, guid: u64, d: &Desc) {
        if self.units.get(&guid).is_some_and(|t| t.d == *d) {
            return;
        }
        for slot in 0..TOTAL {
            self.sync_slot(ctx, guid, d, slot);
        }
    }

    /// `Track`: the record, seeded on first sight or when the guid names a new object; whether
    /// it was seeded.
    fn track(&mut self, ctx: &Ctx, guid: u64, object: Entity, d: &Desc, full: bool) -> bool {
        match self.units.get(&guid) {
            Some(t) if t.object == object => false,
            Some(_) => {
                self.seed(ctx, guid, object, d, true);
                true
            }
            None => {
                self.seed(ctx, guid, object, d, full);
                true
            }
        }
    }

    /// `IDForSlot`.
    fn id_for_slot(&mut self, ctx: &Ctx, u: &Unit, slot: usize) -> u32 {
        if u.guid == 0 {
            return 0;
        }
        if !self.track(ctx, u.guid, u.object, &u.d, false) {
            self.sync_slot(ctx, u.guid, &u.d, slot);
        }
        self.units.get(&u.guid).map_or(0, |t| t.id[slot])
    }

    /// `SlotForID`.
    fn slot_for_id(&mut self, ctx: &Ctx, u: &Unit, id: u32) -> Option<usize> {
        if id == 0 || u.guid == 0 || self.track(ctx, u.guid, u.object, &u.d, false) {
            return None;
        }
        let slot = self.units.get(&u.guid)?.id.iter().position(|x| *x == id)?;
        self.sync_slot(ctx, u.guid, &u.d, slot);
        (self.units.get(&u.guid)?.id[slot] == id).then_some(slot)
    }

    /// `NoteUpdated`.
    pub(crate) fn note_updated(&mut self, guid: u64, slot: usize) {
        let rec = self.recording;
        if let Some(t) = self.units.get_mut(&guid) {
            if slot < TOTAL && t.id[slot] != 0 {
                let id = t.id[slot];
                Self::note_changed(t, rec, id);
            }
        }
    }
}

// ── A unit as the getters read it ────────────────────────────────────────────────────────────

/// A unit in view: its guid, object and fields.
struct Unit {
    guid: u64,
    object: Entity,
    d: Desc,
    is_player: bool,
}

/// `Attribution` plus the self-buff inference (`Attribute`).
fn attribute(book: &BookState, ctx: &Ctx, guid: u64, spell: u32, slot: Option<usize>, now: f64) -> Attribution {
    let mut a = book.source.get(guid, spell, slot, now).unwrap_or_default();
    if a.caster == 0 && ctx.is_self_buff(spell) {
        a.caster = guid;
    }
    a
}

/// `IsPlayerCast`.
fn is_player_cast(book: &BookState, ctx: &Ctx, u: &Unit, slot: usize, now: f64) -> bool {
    let spell = u.d.spell[slot];
    spell != 0 && ctx.is_player_owned(attribute(book, ctx, u.guid, spell, Some(slot), now).caster)
}

/// `MatchesAura`.
fn matches_aura(ctx: &Ctx, m: &Match, player_cast: bool, spell: u32, harmful: bool, cancelable: bool) -> bool {
    let caster_ok = match m.caster {
        CasterMode::Any => true,
        CasterMode::PlayerOnly => player_cast,
        CasterMode::NotPlayer => !player_cast,
    };
    caster_ok
        && m.dispel.passes(ctx.is_dispellable(spell))
        && m.cc.passes(ctx.is_cc(spell))
        && m.cancel.passes(cancelable)
        && (!m.raid || ctx.is_raid(spell, harmful))
}

/// `PopulatedSlotMatches`: the caster lookup only when the match restricts on it.
fn populated_slot_matches(book: &BookState, ctx: &Ctx, u: &Unit, slot: usize, m: &Match, now: f64) -> bool {
    let player_cast = m.caster != CasterMode::Any && is_player_cast(book, ctx, u, slot, now);
    let cancelable = u.d.nibble[slot] & FLAG_CANCELABLE != 0;
    matches_aura(ctx, m, player_cast, u.d.spell[slot], is_slot_harmful(&u.d, slot), cancelable)
}

fn slot_matches_filter(book: &BookState, ctx: &Ctx, u: &Unit, slot: usize, harmful: bool, m: &Match, now: f64) -> bool {
    populated(ctx, &u.d, slot)
        && is_slot_harmful(&u.d, slot) == harmful
        && populated_slot_matches(book, ctx, u, slot, m, now)
}

/// `SlotInFilterOrder`.
fn slot_in_filter_order(harmful: bool, i: usize) -> usize {
    if harmful {
        (i + BUFF_COUNT) % TOTAL
    } else {
        i
    }
}

const RANK_OWN: u8 = 0;
const RANK_CAN_APPLY: u8 = 1;
const RANK_OTHER: u8 = 2;

impl BookState {
    /// `SlotRanks`: built when the unit's aura array changes, held until it changes again.
    fn slot_ranks(&mut self, ctx: &Ctx, u: &Unit, now: f64) -> [u8; TOTAL] {
        if let Some(su) = self.sorted.get(&u.guid) {
            if su.spell == u.d.spell {
                return su.rank;
            }
        }
        let knowledge = ctx.knowledge_key();
        let casters = self.source.casters_for_slots(u.guid, &u.d.spell, now);
        let prev = self.sorted.remove(&u.guid);
        let reuse = prev.as_ref().is_some_and(|p| p.knowledge == knowledge);
        let mut su = SortedUnit { knowledge, spell: u.d.spell, can_apply: [false; TOTAL], rank: [RANK_OTHER; TOTAL] };
        for s in 0..TOTAL {
            let spell = u.d.spell[s];
            su.can_apply[s] = match &prev {
                Some(p) if reuse && p.spell[s] == spell => p.can_apply[s],
                _ => spell != 0 && ctx.can_apply(spell),
            };
            let mut c = casters[s];
            if c == 0 && spell != 0 && ctx.is_self_buff(spell) {
                c = u.guid;
            }
            su.rank[s] = if ctx.is_player_owned(c) {
                RANK_OWN
            } else if su.can_apply[s] {
                RANK_CAN_APPLY
            } else {
                RANK_OTHER
            };
        }
        let rank = su.rank;
        self.sorted.insert(u.guid, su);
        rank
    }

    /// `WalkOrder`.
    fn walk_order(&mut self, ctx: &Ctx, u: &Unit, harmful: bool, now: f64) -> Vec<usize> {
        let rank = self.slot_ranks(ctx, u, now);
        let mut out = Vec::with_capacity(TOTAL);
        for r in [RANK_OWN, RANK_CAN_APPLY, RANK_OTHER] {
            for i in 0..TOTAL {
                let slot = slot_in_filter_order(harmful, i);
                if rank[slot] == r {
                    out.push(slot);
                }
            }
        }
        out
    }

    /// `FindSlotBySpellID`: storage order.
    fn find_slot_by_spell_id(&self, ctx: &Ctx, u: &Unit, spell: u32, harmful: Option<bool>) -> Option<usize> {
        (0..TOTAL).find(|&s| {
            u.d.spell[s] == spell && populated(ctx, &u.d, s) && harmful.is_none_or(|h| is_slot_harmful(&u.d, s) == h)
        })
    }

    /// `EligibleFallbacks`: the cache entries that stand in when the descriptor shows no visible
    /// aura at all.
    fn eligible_fallbacks(&mut self, ctx: &Ctx, u: &Unit, harmful: bool, now: f64) -> Vec<CachedAura> {
        self.source.evict_absent(u.guid, &u.d.spell, now);
        if (0..TOTAL).any(|s| populated(ctx, &u.d, s)) {
            return Vec::new();
        }
        self.source
            .enumerate(u.guid, harmful, now)
            .into_iter()
            .filter(|c| ctx.is_visible(c.spell) && self.find_slot_by_spell_id(ctx, u, c.spell, Some(harmful)).is_none())
            .collect()
    }

    /// `CachedMatches`.
    fn cached_matches(ctx: &Ctx, c: &CachedAura, m: &Match, harmful: bool) -> bool {
        matches_aura(ctx, m, ctx.is_player_owned(c.caster), c.spell, harmful, ctx.spell_cancelable(c.spell, harmful))
    }
}

/// An aura resolved for pushing (`Resolved`).
struct Resolved {
    owner: u64,
    spell: u32,
    helpful: bool,
    applications: u32,
    is_player: bool,
    slot: Option<usize>,
    known: Option<Attribution>,
    instance_id: u32,
    slot_id: i64,
}

/// The out-of-range group member's record array (`Group::MemberStats::AuraArray`).
type GroupArr = [u16; TOTAL];

fn group_visible(ctx: &Ctx, arr: &GroupArr, slot: usize) -> bool {
    arr[slot] != 0 && ctx.is_visible(u32::from(arr[slot]))
}

// ── The query side ───────────────────────────────────────────────────────────────────────────

/// What the book reads at a getter's call.
#[derive(SystemParam)]
pub(crate) struct AuraBookLive<'w, 's> {
    book: Res<'w, AuraBook>,
    spells: Option<Res<'w, crate::ui_action::Spells>>,
    actions: Option<Res<'w, crate::ui_action::PlayerActions>>,
    pet: Option<Res<'w, crate::ui_pet::PetBar>>,
    objects: Objects<'w, 's>,
    stores: crate::ui_unit::views::ViewStores<'w, 's>,
    relations: crate::target::RelationWorld<'w, 's>,
    group: Option<Res<'w, crate::ui_party::GroupState>>,
    durations: Option<Res<'w, crate::ui_aura::AuraDurations>>,
    clock: Option<Res<'w, crate::ui_script::HostClock>>,
    step: Option<Res<'w, benilla_world::frame_pace::FrameStep>>,
}

/// The two clocks at the call: the stamps' (cache and duration packets) and `GetTime`'s.
#[derive(Clone, Copy)]
struct Clocks {
    stamp_now: f64,
    script_now: f64,
}

impl Clocks {
    fn to_script(&self, stamp: f64) -> f64 {
        self.script_now + (stamp - self.stamp_now)
    }
}

impl AuraBookLive<'_, '_> {
    pub(crate) fn answer(&self, q: &AurasNow) -> Option<AurasLive> {
        let (clock, step) = (&self.clock.as_deref()?.0, self.step.as_deref()?);
        let clocks = Clocks {
            stamp_now: crate::ui_aura::stamp_clock_at(step, clock.anchor),
            script_now: clock.ui_now,
        };
        let me_store = self.objects.player().and_then(|e| self.stores.get(e).ok());
        let me = self.relations.me_guid().unwrap_or(0);
        let owner_of = |g: u64| owner(&self.objects, g);
        let ctx = Ctx {
            catalog: self.spells.as_deref().map(|s| &s.catalog),
            durations: self.spells.as_deref().map(|s| &s.durations),
            raid: crate::ui_aura::RaidFilter { book: self.actions.as_deref(), pet: self.pet.as_deref() },
            vision: me_store.map(|s| s.0.player_aura_vision()),
            me,
            pet: me_store.and_then(|s| s.0.unit_pet_guid()).unwrap_or(0),
            owner_of: &owner_of,
        };
        let mut book = self.book.0.lock().ok()?;
        let unit = if q.guid == 0 {
            None
        } else {
            self.stores.by_guid(q.guid, self.objects.store(q.guid)).zip(self.objects.entity(q.guid)).map(|(s, e)| Unit {
                guid: q.guid,
                object: e,
                d: Desc::of(s),
                is_player: q.guid == me,
            })
        };
        let arr = if unit.is_none() && q.guid != 0 {
            self.group.as_deref().map(|g| {
                let records = self.stores.records(&g.stats);
                let mut arr = [0u16; TOTAL];
                for (slot, spell) in crate::ui_party::roster_aura_slots_in(records, q.guid) {
                    if usize::from(slot) < TOTAL {
                        arr[usize::from(slot)] = spell;
                    }
                }
                arr
            })
        } else {
            None
        };
        let mut r = Reader { book: &mut book, ctx: &ctx, live: self, clocks, unit, arr, guid: q.guid };
        Some(r.answer(&q.req))
    }

    /// `FindPlayerBuffRecord` + its until-cancelled flag.
    ///
    /// The mirrored records are a frame behind the cache, whose rebuild fires
    /// `PLAYER_AURAS_CHANGED` at once: a slot they do not hold as `live` does is read off `live`,
    /// which is what the rebuild made its record of.
    fn player_until_cancelled(records: &[(u8, u32, u8)], ctx: &Ctx, live: &Desc, slot: usize) -> Option<bool> {
        let spell_id = live.spell[slot];
        if spell_id == 0 || !crate::ui_aura::shown_in_aura_ui(ctx.catalog, spell_id) {
            return None;
        }
        let flags = records
            .iter()
            .find(|r| usize::from(r.0) == slot && r.1 == spell_id)
            .map_or(live.nibble[slot], |r| r.2);
        let d = ctx.record(spell_id);
        Some(
            crate::ui_aura::until_cancelled(
                d,
                d.and_then(|d| ctx.durations.and_then(|c| c.get(d.duration_index))),
                flags & FLAG_CANCELABLE != 0,
            )
            .unwrap_or(false),
        )
    }
}

/// One getter's run.
struct Reader<'b, 'c, 'l, 'w, 's> {
    book: &'b mut BookState,
    ctx: &'c Ctx<'c>,
    live: &'l AuraBookLive<'w, 's>,
    clocks: Clocks,
    unit: Option<Unit>,
    arr: Option<GroupArr>,
    guid: u64,
}

impl Reader<'_, '_, '_, '_, '_> {
    fn answer(&mut self, req: &AuraReq) -> AurasLive {
        let mut out = AurasLive::default();
        match req {
            AuraReq::Nth { harmful, m, index } => {
                if let Some(r) = self.collect(*harmful, m).into_iter().nth(*index as usize - 1) {
                    out.auras.push(self.push(&r));
                }
            }
            AuraReq::Slots { harmful, m } => {
                out.auras = self
                    .collect(*harmful, m)
                    .into_iter()
                    .map(|r| AuraOut { slot_id: r.slot_id, spell_id: r.spell, ..Default::default() })
                    .collect();
            }
            AuraReq::BySlot(id) => {
                if let Some(r) = self.resolve_slot_id(*id) {
                    out.auras.push(self.push(&r));
                }
            }
            AuraReq::ByInstance(id) => {
                if let Some(u) = &self.unit {
                    if let Some(slot) = self.book.slot_for_id(self.ctx, u, *id) {
                        let r = self.live_slot(slot);
                        out.auras.push(self.push(&r));
                    }
                }
            }
            AuraReq::BySpellId(spell) => {
                if let Some(r) = self.by_spell_id(*spell) {
                    out.auras.push(self.push(&r));
                }
            }
            AuraReq::ByName { name, harmful, m } => {
                if let Some(r) = self.by_name(name, *harmful, m) {
                    out.auras.push(self.push(&r));
                }
            }
            AuraReq::List { filter, rule, reverse } => {
                let mut ids = Vec::new();
                if self.unit.is_some() || self.arr.is_some() {
                    if filter.accepts(false) {
                        ids.extend(self.collect(false, &filter.m));
                    }
                    if filter.accepts(true) {
                        ids.extend(self.collect(true, &filter.m));
                    }
                }
                let mut auras: Vec<AuraOut> = ids.iter().map(|r| self.push(r)).collect();
                sort_auras(&mut auras, *rule, self.ctx.me, self.clocks.script_now);
                if *reverse {
                    auras.reverse();
                }
                out.auras = auras;
            }
            AuraReq::FilteredOut { id, filter } => {
                out.flag = true;
                if let Some(u) = &self.unit {
                    if let Some(slot) = self.book.slot_for_id(self.ctx, u, *id) {
                        let now = self.clocks.stamp_now;
                        out.flag = !(filter.accepts(is_slot_harmful(&u.d, slot))
                            && populated(self.ctx, &u.d, slot)
                            && populated_slot_matches(self.book, self.ctx, u, slot, &filter.m, now));
                    }
                }
            }
            AuraReq::CancelNth { harmful, m, index } => {
                if self.unit.as_ref().is_some_and(|u| u.is_player) {
                    let slot = self
                        .collect_live(*harmful, m)
                        .into_iter()
                        .nth((*index as usize).wrapping_sub(1));
                    if let (Some(slot), Some(u)) = (slot, &self.unit) {
                        let spell = u.d.spell[slot];
                        if let Some(d) = self.ctx.record(spell) {
                            let cancelable = u.d.nibble[slot] & FLAG_CANCELABLE != 0
                                || d.attributes_ex & SPELL_ATTR_EX_CHANNELED_1 != 0;
                            out.cancel = Some((spell, cancelable));
                        }
                    }
                }
            }
        }
        out
    }

    /// The live descriptor slots of one range that match, in walk order (`FindNthSlot`'s walk).
    fn collect_live(&mut self, harmful: bool, m: &Match) -> Vec<usize> {
        let Some(u) = &self.unit else { return Vec::new() };
        let now = self.clocks.stamp_now;
        let order = self.book.walk_order(self.ctx, u, harmful, now);
        order
            .into_iter()
            .filter(|&s| slot_matches_filter(self.book, self.ctx, u, s, harmful, m, now))
            .collect()
    }

    /// `CollectSlots`: the auras of one range passing `m`, in the order the by-index getters
    /// visit them: live slots (or the group array), then the cache fallback.
    fn collect(&mut self, harmful: bool, m: &Match) -> Vec<Resolved> {
        let now = self.clocks.stamp_now;
        let mut out = Vec::new();
        if self.unit.is_some() {
            for slot in self.collect_live(harmful, m) {
                out.push(self.live_slot(slot));
            }
            let u = self.unit.as_ref().expect("unit");
            let fb = self.book.eligible_fallbacks(self.ctx, u, harmful, now);
            let base = if harmful { OPAQUE_CACHE_HARMFUL } else { OPAQUE_CACHE_HELPFUL };
            for (k, c) in fb.iter().enumerate() {
                if BookState::cached_matches(self.ctx, c, m, harmful) {
                    out.push(self.cached(c, harmful, base + k as i64));
                }
            }
            return out;
        }
        let Some(arr) = self.arr else { return out };
        self.book.source.observe_group_auras(self.guid, &arr, self.ctx, now);
        let range = if harmful { BUFF_COUNT..TOTAL } else { 0..BUFF_COUNT };
        for slot in range {
            if self.group_slot_matches(&arr, slot, m) {
                out.push(self.group_slot(&arr, slot));
            }
        }
        let fb = self.group_fallbacks(&arr, harmful);
        let base = if harmful { OPAQUE_GROUP_CACHE_HARMFUL } else { OPAQUE_GROUP_CACHE_HELPFUL };
        for (k, c) in fb.iter().enumerate() {
            if BookState::cached_matches(self.ctx, c, m, harmful) {
                out.push(self.cached(c, harmful, base + k as i64));
            }
        }
        out
    }

    fn live_slot(&mut self, slot: usize) -> Resolved {
        let u = self.unit.as_ref().expect("unit");
        let id = self.book.id_for_slot(self.ctx, u, slot);
        Resolved {
            owner: u.guid,
            spell: u.d.spell[slot],
            helpful: !is_slot_harmful(&u.d, slot),
            applications: u32::from(u.d.stacks[slot].max(1)),
            is_player: u.is_player,
            slot: Some(slot),
            known: None,
            instance_id: id,
            slot_id: slot as i64,
        }
    }

    fn cached(&self, c: &CachedAura, harmful: bool, slot_id: i64) -> Resolved {
        Resolved {
            owner: self.guid,
            spell: c.spell,
            helpful: !harmful,
            applications: 1,
            is_player: false,
            slot: c.slot,
            known: Some(Attribution { caster: c.caster, expiration: c.expiration, duration_ms: c.duration_ms }),
            instance_id: 0,
            slot_id,
        }
    }

    fn group_slot(&self, arr: &GroupArr, slot: usize) -> Resolved {
        Resolved {
            owner: self.guid,
            spell: u32::from(arr[slot]),
            helpful: slot < BUFF_COUNT,
            applications: 1,
            is_player: false,
            slot: None,
            known: None,
            instance_id: 0,
            slot_id: OPAQUE_GROUP + slot as i64,
        }
    }

    /// `GroupSlotMatches`.
    fn group_slot_matches(&self, arr: &GroupArr, slot: usize, m: &Match) -> bool {
        if !group_visible(self.ctx, arr, slot) {
            return false;
        }
        let id = u32::from(arr[slot]);
        let now = self.clocks.stamp_now;
        let player_cast = m.caster != CasterMode::Any
            && self.ctx.is_player_owned(attribute(self.book, self.ctx, self.guid, id, None, now).caster);
        let harmful = slot >= BUFF_COUNT;
        matches_aura(self.ctx, m, player_cast, id, harmful, self.ctx.spell_cancelable(id, harmful))
    }

    /// `EligibleGroupFallbacks`: only for an entirely empty array.
    fn group_fallbacks(&self, arr: &GroupArr, harmful: bool) -> Vec<CachedAura> {
        if (0..TOTAL).any(|s| group_visible(self.ctx, arr, s)) {
            return Vec::new();
        }
        self.book
            .source
            .enumerate(self.guid, harmful, self.clocks.stamp_now)
            .into_iter()
            .filter(|c| self.ctx.is_visible(c.spell) && !arr.iter().any(|s| u32::from(*s) == c.spell))
            .collect()
    }

    /// `ResolveSlotID`.
    fn resolve_slot_id(&mut self, id: i64) -> Option<Resolved> {
        if id < 0 {
            return None;
        }
        let (kind, k) = (id / STRIDE, (id % STRIDE) as usize);
        let now = self.clocks.stamp_now;
        match kind {
            0 => {
                let u = self.unit.as_ref()?;
                (k < TOTAL && populated(self.ctx, &u.d, k)).then(|| self.live_slot(k))
            }
            1 | 2 => {
                let u = self.unit.as_ref()?;
                let harmful = kind == 2;
                let fb = self.book.eligible_fallbacks(self.ctx, u, harmful, now);
                fb.get(k).map(|c| self.cached(c, harmful, id))
            }
            3 => {
                let arr = self.arr?;
                if k >= TOTAL {
                    return None;
                }
                self.book.source.observe_group_auras(self.guid, &arr, self.ctx, now);
                group_visible(self.ctx, &arr, k).then(|| self.group_slot(&arr, k))
            }
            4 | 5 => {
                let arr = self.arr?;
                let harmful = kind == 5;
                self.group_fallbacks(&arr, harmful).get(k).map(|c| self.cached(c, harmful, id))
            }
            _ => None,
        }
    }

    fn by_spell_id(&mut self, spell: u32) -> Option<Resolved> {
        if let Some(u) = &self.unit {
            let slot = self.book.find_slot_by_spell_id(self.ctx, u, spell, None)?;
            return Some(self.live_slot(slot));
        }
        let arr = self.arr?;
        self.book.source.observe_group_auras(self.guid, &arr, self.ctx, self.clocks.stamp_now);
        if let Some(slot) = (0..TOTAL).find(|&s| u32::from(arr[s]) == spell && group_visible(self.ctx, &arr, s)) {
            let mut r = self.group_slot(&arr, slot);
            r.slot_id = 0;
            return Some(r);
        }
        for harmful in [false, true] {
            if let Some(c) = self.group_fallbacks(&arr, harmful).into_iter().find(|c| c.spell == spell) {
                return Some(self.cached(&c, harmful, 0));
            }
        }
        None
    }

    fn name_is(&self, spell: u32, name: &str) -> bool {
        self.ctx.record(spell).is_some_and(|d| d.name == name)
    }

    /// `FindSlotBySpellName` / `PushGroupAuraBySpellName`.
    fn by_name(&mut self, name: &str, harmful: Option<bool>, m: &Match) -> Option<Resolved> {
        let now = self.clocks.stamp_now;
        if let Some(u) = &self.unit {
            let order = self.book.walk_order(self.ctx, u, harmful.unwrap_or(false), now);
            let slot = order.into_iter().find(|&s| {
                populated(self.ctx, &u.d, s)
                    && self.name_is(u.d.spell[s], name)
                    && harmful.is_none_or(|h| is_slot_harmful(&u.d, s) == h)
                    && populated_slot_matches(self.book, self.ctx, u, s, m, now)
            })?;
            return Some(self.live_slot(slot));
        }
        let arr = self.arr?;
        self.book.source.observe_group_auras(self.guid, &arr, self.ctx, now);
        let start = if harmful == Some(true) { BUFF_COUNT } else { 0 };
        let end = if harmful == Some(false) { BUFF_COUNT } else { TOTAL };
        for slot in start..end {
            let id = u32::from(arr[slot]);
            if id != 0 && self.name_is(id, name) && self.group_slot_matches(&arr, slot, m) {
                let mut r = self.group_slot(&arr, slot);
                r.slot_id = 0;
                return Some(r);
            }
        }
        for h in [false, true] {
            if harmful.is_some_and(|x| x != h) {
                continue;
            }
            let hit = self
                .group_fallbacks(&arr, h)
                .into_iter()
                .find(|c| self.name_is(c.spell, name) && BookState::cached_matches(self.ctx, c, m, h));
            if let Some(c) = hit {
                return Some(self.cached(&c, h, 0));
            }
        }
        None
    }

    /// `ResolveTiming` + `ResolveDisplay`: the aura as pushed.
    fn push(&self, r: &Resolved) -> AuraOut {
        let ctx = self.ctx;
        let now = self.clocks.stamp_now;
        let spell = r.spell;
        let d = ctx.record(spell);
        let mut duration = if spell != 0 { base_duration_seconds(ctx, spell) } else { 0.0 };
        // Expiration on the script clock; 0 = none.
        let mut expiration = 0.0;
        let mut caster = 0;
        let mut until_cancelled = false;
        let mut exact = false;
        if r.is_player && spell != 0 {
            if let Some(slot) = r.slot {
                until_cancelled = self.until_cancelled(slot).unwrap_or(false);
                if let Some((exp, ms)) = self.player_timing(slot) {
                    expiration = exp;
                    if ms != 0 {
                        duration = f64::from(ms) * 0.001;
                        exact = true;
                    }
                }
            }
        }
        if spell != 0 && r.owner != 0 {
            let mut a = match r.known {
                Some(k) => k,
                None => attribute(self.book, ctx, r.owner, spell, r.slot, now),
            };
            if a.caster == 0 && ctx.is_self_buff(spell) {
                a.caster = r.owner;
            }
            if expiration == 0.0 && a.expiration != 0.0 && a.expiration > now {
                expiration = self.clocks.to_script(a.expiration);
            }
            if a.duration_ms != 0 && !exact {
                duration = f64::from(a.duration_ms) * 0.001;
            }
            caster = a.caster;
        }
        if until_cancelled || expiration == 0.0 {
            duration = 0.0;
            expiration = 0.0;
        }
        // `ResolveDisplay`.
        let harmful_raid = !r.helpful && ctx.is_raid(spell, true);
        let cast_by_player = is_player_guid(caster);
        AuraOut {
            slot_id: r.slot_id,
            name: d.map(|d| d.name.clone()),
            icon: d.and_then(|d| d.icon.clone()),
            applications: r.applications,
            spell_id: spell,
            dispel_name: d.zip(ctx.catalog).and_then(|(d, c)| c.dispel_name(d)).map(str::to_string),
            helpful: r.helpful,
            duration,
            expiration,
            caster,
            instance_id: r.instance_id,
            cast_by_player,
            from_player_or_pet: cast_by_player || is_pet_guid(caster),
            can_apply: ctx.can_apply(spell),
            is_raid: if r.helpful { ctx.is_raid(spell, false) } else { harmful_raid },
            can_dispel: harmful_raid,
            stealable: self.is_stealable(r.owner, d, r.helpful),
        }
    }

    /// [`AuraBookLive::player_until_cancelled`] for this read's unit.
    fn until_cancelled(&self, slot: usize) -> Option<bool> {
        let live = &self.unit.as_ref()?.d;
        AuraBookLive::player_until_cancelled(&self.book.player_records, self.ctx, live, slot)
    }

    /// `PlayerAuraTiming`: the engine's expiry (script clock) and the applied duration in ms.
    fn player_timing(&self, slot: usize) -> Option<(f64, u32)> {
        if self.until_cancelled(slot) != Some(false) {
            return None;
        }
        let durations = self.live.durations.as_deref()?;
        let exp = durations.expiry(slot as u8, self.clocks.stamp_now, self.clocks.script_now);
        if exp == 0.0 || exp <= self.clocks.script_now {
            return None;
        }
        let mut ms = self.book.player_ms[slot];
        if self.book.player_remaining_only[slot] && ms != 0 {
            let spell = self.unit.as_ref().map_or(0, |u| u.d.spell[slot]);
            let base = (base_duration_seconds(self.ctx, spell) * 1000.0) as u32;
            if base > ms {
                ms = base;
            }
        }
        Some((exp, ms))
    }

    /// `IsStealable`.
    fn is_stealable(&self, unit_guid: u64, d: Option<&SpellDisplay>, helpful: bool) -> bool {
        let Some(d) = d else { return false };
        if !helpful || unit_guid == 0 {
            return false;
        }
        let mask = {
            // A shared borrow of the book: the mask's cache is refreshed in `refresh_dispels`.
            self.book.dispel_cache.1
        };
        if d.dispel >= 32 || mask & (1 << d.dispel) == 0 {
            return false;
        }
        if d.attributes & SPELL_ATTR_PASSIVE != 0 || d.attributes_ex & SPELL_ATTR_EX_CHANNELED != 0 {
            return false;
        }
        if d.effects.iter().any(|e| matches!(*e, SPELL_EFFECT_PERSISTENT_AREA_AURA | SPELL_EFFECT_APPLY_AREA_AURA_PARTY)) {
            return false;
        }
        let rel = &self.live.relations;
        let (Some(me), Some(me_store), Some(unit)) = (
            rel.me_guid(),
            self.live.objects.player().and_then(|e| self.live.stores.get(e).ok()),
            self.live.stores.by_guid(unit_guid, self.live.objects.store(unit_guid)),
        ) else {
            return false;
        };
        let world = rel.get();
        world.can_attack(&rel.unit_of(me, me_store), &rel.unit_of(unit_guid, unit))
    }
}

/// `SpellBaseDurationSeconds`: the duration row's base, -1 infinite (0), negatives absolute.
pub(crate) fn base_duration_seconds(ctx: &Ctx, spell: u32) -> f64 {
    let Some(d) = ctx.record(spell) else { return 0.0 };
    let Some(row) = ctx.durations.and_then(|c| c.get(d.duration_index)) else { return 0.0 };
    if row.base_ms == -1 {
        return 0.0;
    }
    f64::from(row.base_ms.unsigned_abs()) * 0.001
}

/// `SortSlots` over the pushed auras: `Before`'s rules, stable, ending on the instance ID.
fn sort_auras(auras: &mut [AuraOut], rule: u8, me: u64, now: f64) {
    if rule == 0 || auras.len() < 2 {
        return;
    }
    use std::cmp::Ordering as O;
    let own = |a: &AuraOut| a.caster != 0 && a.caster == me;
    let has_end = |a: &AuraOut| a.expiration != 0.0;
    let remaining = |a: &AuraOut| if has_end(a) { ((a.expiration - now).max(0.0) * 1000.0) as u32 } else { 0 };
    let exp = |a: &AuraOut, b: &AuraOut| -> O {
        if has_end(a) != has_end(b) {
            return if has_end(a) { O::Less } else { O::Greater };
        }
        if !has_end(a) {
            return O::Equal;
        }
        remaining(a).cmp(&remaining(b))
    };
    let ownership = |a: &AuraOut, b: &AuraOut| -> O {
        if own(a) != own(b) {
            return if own(a) { O::Less } else { O::Greater };
        }
        if a.can_apply != b.can_apply {
            return if a.can_apply { O::Less } else { O::Greater };
        }
        O::Equal
    };
    let names = |a: &AuraOut, b: &AuraOut| -> O {
        match (&a.name, &b.name) {
            (Some(x), Some(y)) => {
                let folded = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
                folded.then_with(|| x.cmp(y))
            }
            (Some(_), None) => O::Less,
            (None, Some(_)) => O::Greater,
            (None, None) => O::Equal,
        }
    };
    auras.sort_by(|a, b| {
        let c = match rule {
            1 => ownership(a, b),
            2 => {
                if own(a) != own(b) {
                    if own(a) { O::Greater } else { O::Less }
                } else {
                    exp(a, b).reverse()
                }
            }
            3 => ownership(a, b).then_with(|| exp(a, b)),
            4 => exp(a, b),
            5 => ownership(a, b).then_with(|| names(a, b)),
            6 => names(a, b),
            _ => return O::Equal,
        };
        c.then_with(|| a.instance_id.cmp(&b.instance_id))
    });
}

// ── The book's systems ───────────────────────────────────────────────────────────────────────

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    use benilla_protocol::SessionEventKind as K;
    app.init_resource::<AuraBook>()
        .add_systems(
            Update,
            (probe_turtle, refresh_dispel_mask, mirror_player_cache, drain_deltas.run_if(crate::ui_script::ingame_ui_up)),
        )
        // Ahead of the engine's handler, as upstream's subscribers run before it.
        .net_handler_ahead(K::AuraDuration, duration_packet)
        .add_systems(OnExit(crate::client_state::ClientState::InWorld), reset_player_durations);
    source::build(app);
}

/// The player's duration packets (`Data.cpp` `OnPacket`): the applied duration per slot, and
/// whether it is only the remainder of an aura the character already held.
fn duration_packet(
    In(ev): In<benilla_protocol::SessionEvent>,
    book: Res<AuraBook>,
    me: Query<&ObjectStore, With<crate::net::SelfPlayer>>,
    guid: Res<crate::net::SelfGuid>,
) {
    let benilla_protocol::SessionEvent::AuraDuration { slot, remaining_ms } = ev else { return };
    let slot = usize::from(slot);
    if slot >= TOTAL {
        return;
    }
    let Ok(mut b) = book.0.lock() else { return };
    let player = me.single().ok();
    let spell = player.map_or(0, |s| Desc::of(s).spell[slot]);
    let previous = b.player_ms[slot];
    b.player_ms[slot] = if remaining_ms > 0 { remaining_ms as u32 } else { 0 };
    b.player_remaining_only[slot] = player.is_none() || (spell != 0 && previous == 0);
    let me = guid.0.unwrap_or(0);
    b.note_updated(me, slot);
    if spell != 0 && previous != 0 && remaining_ms > 0 {
        b.source.signal_refreshed(me, spell, Some(slot));
    }
}

/// The glue screen ends the table: the next login's burst must find no earlier duration.
fn reset_player_durations(book: Res<AuraBook>) {
    if let Ok(mut b) = book.0.lock() {
        b.player_ms = [0; TOTAL];
    }
}

/// `OffensiveDispelMask`'s rebuild when what the player and pet know changes.
fn refresh_dispel_mask(
    book: Res<AuraBook>,
    spells: Option<Res<crate::ui_action::Spells>>,
    actions: Option<Res<crate::ui_action::PlayerActions>>,
    pet: Option<Res<crate::ui_pet::PetBar>>,
    objects: Objects,
) {
    let me = objects.player_fields();
    let owner_of = |g: u64| owner(&objects, g);
    let ctx = Ctx {
        catalog: spells.as_deref().map(|s| &s.catalog),
        durations: spells.as_deref().map(|s| &s.durations),
        raid: crate::ui_aura::RaidFilter { book: actions.as_deref(), pet: pet.as_deref() },
        vision: me.map(|f| f.player_aura_vision()),
        me: 0,
        pet: me.and_then(|f| f.unit_pet_guid()).unwrap_or(0),
        owner_of: &owner_of,
    };
    let Ok(mut b) = book.0.lock() else { return };
    let mut cache = b.dispel_cache;
    ctx.offensive_dispel_mask(&mut cache);
    b.dispel_cache = cache;
}

impl BookState {
    /// `SetRecording`: off drops what was pending.
    fn set_recording(&mut self, on: bool) {
        if on == self.recording {
            return;
        }
        self.recording = on;
        if !on {
            for t in self.units.values_mut() {
                t.full = false;
                t.added.clear();
                t.updated.clear();
                t.removed.clear();
            }
        }
    }

    /// `OnAuraChange`: an engine aura handler named `slot`; `at` is the unit's fields as that
    /// handler saw them, `live` as they stand now (a first sight is seeded from them, as news).
    pub(crate) fn on_aura_change(&mut self, ctx: &Ctx, guid: u64, object: Entity, live: &Desc, at: &Desc, slot: usize) {
        if guid == 0 || slot >= TOTAL {
            return;
        }
        if !self.track(ctx, guid, object, live, true) {
            self.sync_slot(ctx, guid, at, slot);
        }
    }

    /// `Drain`: every tracked unit brought in line with its fields (re-seeded as a full update
    /// when its guid names a new object, forgotten when gone), and the change sets taken.
    fn drain(&mut self, ctx: &Ctx, objects: &Objects) -> Vec<(u64, bool, Vec<u32>, Vec<u32>, Vec<u32>)> {
        let mut out = Vec::new();
        let guids: Vec<u64> = self.units.keys().copied().collect();
        for guid in guids {
            let (Some(e), Some(s)) = (objects.entity(guid), objects.store(guid)) else {
                self.units.remove(&guid);
                self.sorted.remove(&guid);
                continue;
            };
            let d = Desc::of(s);
            if self.units.get(&guid).is_some_and(|t| t.object != e) {
                self.seed(ctx, guid, e, &d, true);
            } else {
                self.sync_all(ctx, guid, &d);
            }
            let t = self.units.get_mut(&guid).expect("tracked");
            if t.full || !t.added.is_empty() || !t.updated.is_empty() || !t.removed.is_empty() {
                out.push((guid, t.full, std::mem::take(&mut t.added), std::mem::take(&mut t.updated), std::mem::take(&mut t.removed)));
                t.full = false;
            }
        }
        out
    }

    /// `OnWorldTick`'s sweep, while nobody records: units that left view are forgotten.
    fn sweep(&mut self, objects: &Objects) {
        self.units.retain(|g, _| objects.entity(*g).is_some());
        self.sorted.retain(|g, _| objects.entity(*g).is_some());
    }
}

/// [`BookState::player_records`], refreshed when the cache changes.
fn mirror_player_cache(cache: Option<Res<crate::ui_aura::PlayerAuraCache>>, book: Res<AuraBook>) {
    let Some(cache) = cache.filter(|c| c.is_changed()) else { return };
    if let Ok(mut b) = book.0.lock() {
        b.player_records = cache.auras.iter().map(|c| (c.slot, c.spell_id, c.flags)).collect();
    }
}

/// What the delta's drain reads besides the VM.
#[derive(SystemParam)]
struct DeltaWorld<'w, 's> {
    book: Res<'w, AuraBook>,
    spells: Option<Res<'w, crate::ui_action::Spells>>,
    actions: Option<Res<'w, crate::ui_action::PlayerActions>>,
    pet: Option<Res<'w, crate::ui_pet::PetBar>>,
    objects: Objects<'w, 's>,
    step: Option<Res<'w, benilla_world::frame_pace::FrameStep>>,
}

/// `Delta.cpp`'s `OnWorldTick`: recording while a frame listens for `UNIT_AURA_DELTA`, each
/// unit's change set drained and fired every frame; otherwise the instance table's once-a-second
/// sweep (`Instance.cpp`'s `OnWorldTick`).
fn drain_deltas(mut vm: crate::script_calls::VmWith<DeltaWorld<'static, 'static>>, mut last_sweep: Local<f64>) {
    let listening = vm.run(|s| s.is_some_and(|s| benilla_ui::script::octo_mods::classicapi::auras::delta_listening(s.lua())));
    let deltas = {
        let w = vm.own();
        let now = w.step.as_deref().map_or(0.0, |s| s.elapsed_secs_f64());
        let me = w.objects.player_fields();
        let owner_of = |g: u64| owner(&w.objects, g);
        let ctx = Ctx {
            catalog: w.spells.as_deref().map(|s| &s.catalog),
            durations: w.spells.as_deref().map(|s| &s.durations),
            raid: crate::ui_aura::RaidFilter { book: w.actions.as_deref(), pet: w.pet.as_deref() },
            vision: me.map(|f| f.player_aura_vision()),
            me: 0,
            pet: me.and_then(|f| f.unit_pet_guid()).unwrap_or(0),
            owner_of: &owner_of,
        };
        let Ok(mut b) = w.book.0.lock() else { return };
        b.set_recording(listening);
        if listening {
            b.drain(&ctx, &w.objects)
        } else {
            if now - *last_sweep >= 1.0 || now < *last_sweep {
                *last_sweep = now;
                b.sweep(&w.objects);
            }
            Vec::new()
        }
    };
    if deltas.is_empty() {
        return;
    }
    vm.run(|script| {
        let Some(script) = script else { return };
        for (guid, full, added, updated, removed) in deltas {
            let tokens = script.unit_tokens_of(guid);
            let _ = benilla_ui::script::octo_mods::classicapi::auras::fire_delta(
                script.lua(),
                guid,
                &tokens,
                full,
                [&added, &updated, &removed],
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use benilla_formats::{SpellCatalog, SpellDisplay, SpellDuration, SpellDurationCatalog};
    use benilla_protocol::messages::ObjectType;
    use benilla_protocol::{EntityKind, ObjectFields, SessionEvent};
    use benilla_ui::script::UiScript;
    use bevy::prelude::*;

    const ME: u64 = 0x7;
    /// Two buffs someone else cast, so only the duration packets time them.
    const RALLYING: u32 = 22888;
    const SPIRIT: u32 = 24425;
    /// `UNIT_FIELD_AURA` and `UNIT_FIELD_AURAFLAGS`.
    const AURA: u16 = 47;
    const AURAFLAGS: u16 = 95;

    fn spells() -> crate::ui_action::Spells {
        let row = |id: u32| {
            (id, SpellDisplay { id, name: format!("Spell {id}"), duration_index: 1, ..Default::default() })
        };
        crate::ui_action::Spells {
            catalog: SpellCatalog::from_displays([row(RALLYING), row(SPIRIT)].into_iter().collect()),
            durations: SpellDurationCatalog::from_rows([(
                1,
                SpellDuration { base_ms: 7_200_000, per_level_ms: 0, max_ms: 7_200_000 },
            )]),
            ..crate::ui_action::Spells::empty_for_tests()
        }
    }

    /// A buff bar that paints on `PLAYER_AURAS_CHANGED` alone, as pfUI's does, hears the event with
    /// the auras' times readable: at the login's cascade, whose durations came ahead of the
    /// character, and at a buff gained later.
    #[test]
    fn a_buff_bar_reads_the_times_inside_player_auras_changed() {
        let mut app = crate::game_plugins::schedule_tests::headless_client_with(|app| {
            // The book alone: other queues are the process's, and fill from the tests beside this.
            super::build(app);
        });
        app.insert_resource(bevy::ecs::error::DefaultErrorHandler(bevy::ecs::error::ignore));
        let (tx, _sent) = crossbeam_channel::unbounded();
        app.insert_resource(crate::net::NetCommands(tx));
        let (inbound, rx) = crossbeam_channel::unbounded();
        app.insert_resource(crate::net::NetEvents::for_test(rx));
        app.update();
        app.insert_resource(spells());
        let script = UiScript::new().expect("a VM");
        script
            .run(
                r#"Seen = {}
                local f = CreateFrame("Frame")
                f:RegisterEvent("PLAYER_AURAS_CHANGED")
                f:SetScript("OnEvent", function()
                    local line = ""
                    for i = 1, 2 do
                        local a = C_UnitAuras.GetAuraDataByIndex("player", i, "HELPFUL")
                        if a then
                            line = line .. a.spellId .. "=" .. a.duration .. (a.expirationTime > 0 and "+" or "-") .. " "
                        end
                    end
                    table.insert(Seen, line)
                end)"#,
            )
            .unwrap();
        app.insert_non_send_resource(script);
        app.insert_resource(State::new(crate::client_state::ClientState::InWorld));
        benilla_world::world_point::init_world_point_resources(app.world_mut());
        app.world_mut().resource_mut::<crate::net::SelfGuid>().0 = Some(ME);
        let mut frame = |events: Vec<SessionEvent>| -> Vec<String> {
            for ev in events {
                inbound.send(ev).expect("the inbound channel");
            }
            app.update();
            crate::script_calls::eval_in_vm(app.world(), "local s = Seen Seen = {} return s")
        };

        let login = frame(vec![
            SessionEvent::AuraDuration { slot: 0, remaining_ms: 3_600_000 },
            SessionEvent::ObjectCreate {
                guid: ME,
                kind: EntityKind::Player,
                display_id: None,
                position: [0.0; 3],
                orientation: 0.0,
                scale: 1.0,
                speeds: None,
                mover: None,
                transport_progress: None,
                transport: None,
                spline: None,
                fields: ObjectFields::from_pairs(&[(2, 0x19), (AURA, RALLYING), (AURAFLAGS, 0x9)])
                    .into_created(ObjectType::Player),
            },
            SessionEvent::ObjectUpdateEnd,
        ]);
        assert_eq!(login.last().map(String::as_str), Some("22888=7200+ "), "the login: {login:?}");

        let gained = frame(vec![
            SessionEvent::AuraDuration { slot: 1, remaining_ms: 7_200_000 },
            SessionEvent::ObjectValues {
                guid: ME,
                fields: ObjectFields::from_pairs(&[(AURA + 1, SPIRIT), (AURAFLAGS, 0x99)]),
            },
            SessionEvent::ObjectUpdateEnd,
        ]);
        assert_eq!(
            gained.last().map(String::as_str),
            Some("22888=7200+ 24425=7200+ "),
            "a buff gained: {gained:?}"
        );
    }
}
