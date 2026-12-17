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
        .net_handler(K::AttackerState, cast_event)
        .net_handler(K::SpellHealLog, healing_text)
        .net_handler(K::PeriodicAuraLog, healing_text);
    // The sound drivers `GetSoundDevices` lists: the output devices, read once off the main
    // thread (an enumeration can stall), the host default as the one in use.
    std::thread::Builder::new()
        .name("superwow-sound-drivers".into())
        .spawn(|| {
            use cpal::traits::{DeviceTrait, HostTrait};
            let host = cpal::default_host();
            let name = |d: &cpal::Device| d.description().ok().map(|x| x.name().to_string());
            let default = host.default_output_device().as_ref().and_then(name);
            let names: Vec<String> = host
                .output_devices()
                .map(|ds| ds.filter_map(|d| name(&d)).collect())
                .unwrap_or_default();
            let current = default.and_then(|d| names.iter().position(|n| *n == d)).unwrap_or(0) as i32;
            if let Ok(mut s) = benilla_ui::script::octo_mods::superwow::SOUND_DRIVERS.lock() {
                *s = (names, current);
            }
        })
        .ok();
    if let Some(home) = crate::local_state::home() {
        set_imports_dir(home.join("Imports"));
    }
    app.add_systems(Update, (seat_spell_table, apply_local_marks, publish_raid_marks, publish_tracked, mirror_cvars, publish_self, loot_sparkle, combat_log_adds));
}

/// The live CVars, each applied when its own value changes (the mod writes the reference's
/// constants as `SetCVar` runs, so a later write by nampower to the same reach wins):
/// - `FoV`: the camera field in radians (SuperAPI's slider, 0.1 to 3.14), in place of the
///   reference's π/2 (`benilla_world::view::OCTO_FOV`).
/// - `NameplateRange`: the nameplate reach, 10 to 80 yd (`crate::vplates::OCTO_PLATE_RANGE`).
/// - `ChatBubbleRange`: the chat-bubble reach, 10 to 200 yd (`crate::chat_bubble::OCTO_BUBBLE_RANGE`).
/// - `ChatBubblesRaid` / `Battleground` / `Whisper` bubble those kinds, and `ChatBubblesCreatures`
///   0 takes monster say and yell out (`crate::chat_bubble::OCTO_BUBBLES[0]`).
fn mirror_cvars(
    cvars: Option<Res<crate::cvars::Cvars>>,
    sound: Option<ResMut<crate::sound::SoundConfig>>,
    mut seen: Local<HashMap<&'static str, String>>,
) {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(cvars) = cvars else { return };
    if !cvars.is_changed() {
        return;
    }
    let mut changed = |name: &'static str| -> Option<f32> {
        let v = cvars.get(name)?;
        if seen.get(name).is_some_and(|s| s == v) {
            return None;
        }
        seen.insert(name, v.to_string());
        Some(crate::cvars::record_float(v))
    };
    if let Some(f) = changed("FoV") {
        let f = if f.is_finite() && f > 0.0 { f.clamp(0.1, 3.14) } else { 0.0 };
        benilla_world::view::OCTO_FOV.store(f.to_bits(), Relaxed);
    }
    if let Some(r) = changed("NameplateRange") {
        crate::vplates::OCTO_PLATE_RANGE.store(r.clamp(10.0, 80.0).to_bits(), Relaxed);
    }
    // `NameplateMotion`, read as an integer (`[cvar+0x28]` in `0x10005090`): 1 the reference's
    // seat, 2 "Smart" and 3 "Compact" the DLL's solvers, anything else "Overlap"
    // (`crate::vplates::OCTO_PLATE_MOTION`).
    if let Some(m) = changed("NameplateMotion") {
        let m = m as i32;
        crate::vplates::OCTO_PLATE_MOTION.store(if (1..=3).contains(&m) { m as u8 } else { 0 }, Relaxed);
    }
    // `SelectionCircleStyle`: the DLL's own branches (`0x10001c70`, `0x10001d90`) read it as an
    // integer, so anything past 4 draws as 4 (`crate::target::ring::OCTO_RING_STYLE`).
    if let Some(v) = changed("SelectionCircleStyle") {
        crate::target::ring::OCTO_RING_STYLE.store((v as i32).clamp(0, 255) as u8, Relaxed);
    }
    // `BackgroundSound`: keep the audio playing while the window is unfocused, the same knob as
    // `Sound_EnableSoundWhenGameIsInBG`.
    if let Some(b) = changed("BackgroundSound") {
        if let Some(mut sound) = sound {
            sound.background_sound = b != 0.0;
        }
    }
    // `UncapSounds`: every voice bus but bus 1 skips its cap (`crate::sound::OCTO_UNCAP_SOUNDS`).
    if let Some(u) = changed("UncapSounds") {
        crate::sound::OCTO_UNCAP_SOUNDS.store(u != 0.0, Relaxed);
    }
    if let Some(r) = changed("ChatBubbleRange") {
        crate::chat_bubble::OCTO_BUBBLE_RANGE.store(r.clamp(10.0, 200.0).to_bits(), Relaxed);
    }
    let mut kinds = false;
    for name in ["ChatBubblesRaid", "ChatBubblesBattleground", "ChatBubblesWhisper", "ChatBubblesCreatures"] {
        kinds |= changed(name).is_some();
    }
    if kinds {
        use crate::chat_bubble as b;
        let on = |name| cvars.flag(name).unwrap_or(false);
        let mut bits = 0;
        if on("ChatBubblesRaid") { bits |= b::OCTO_BUBBLE_RAID; }
        if on("ChatBubblesBattleground") { bits |= b::OCTO_BUBBLE_BATTLEGROUND; }
        if on("ChatBubblesWhisper") { bits |= b::OCTO_BUBBLE_WHISPER; }
        if !cvars.flag("ChatBubblesCreatures").unwrap_or(true) { bits |= b::OCTO_BUBBLE_NO_CREATURES; }
        b::OCTO_BUBBLES[0].store(bits, Relaxed);
    }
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

/// SuperWoW's `UNIT_CASTEVENT(casterGuid, targetGuid, event, spellId, castDurationMs)`, from the
/// DLL's hooks: "START" at any unit's cast start, with its cast time (`0x10001510`); at the cast's
/// go (`0x10001630`), "CHANNEL" for a channeled spell (`AttributesEx & 0x44`) with its
/// `SpellDuration` base, else "CAST" with 0; "FAIL" on `SMSG_SPELL_FAILED_OTHER`, which the server
/// sends the caster too (`0x10003930`); "MAINHAND" or "OFFHAND" (`HITINFO_LEFTSWING`) for every
/// melee swing, as Attack (6603), 0 (`0x10003db0`). Guids are "0x" and 16 hex digits; the target is
/// "" unless it is held (a FAIL's always is).
fn cast_event(
    In(ev): In<benilla_protocol::SessionEvent>,
    index: Res<crate::net::GuidIndex>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let (caster, target, kind, spell, ms) = match ev {
        E::SpellStart { caster, spell_id, cast_time_ms, target, .. } => {
            (caster, target.unwrap_or(0), "START", spell_id, cast_time_ms)
        }
        E::SpellGo { caster, spell_id, target, go_target, .. } => {
            let Some(d) = spells.as_deref().and_then(|s| s.catalog.get(spell_id)) else { return };
            let channel = d.attributes_ex & 0x44 != 0;
            let ms = if channel {
                spells.as_deref().and_then(|s| s.durations.get(d.duration_index)).map_or(0, |r| r.base_ms.max(0) as u32)
            } else {
                0
            };
            (caster, target.or(go_target).unwrap_or(0), if channel { "CHANNEL" } else { "CAST" }, spell_id, ms)
        }
        E::SpellFailedOther { caster, spell_id } => (caster, 0, "FAIL", spell_id, 0),
        E::AttackerState(a) => {
            let hand = if a.hit_info & 0x4 != 0 { "OFFHAND" } else { "MAINHAND" };
            (a.attacker, a.victim, hand, 6603, 0)
        }
        _ => return,
    };
    if caster == 0 {
        return;
    }
    let s = |t: String| benilla_ui::script::ScriptValue::Str(t);
    let target = if target != 0 && index.0.contains_key(&target) { format!("0x{target:016X}") } else { String::new() };
    let args = vec![
        s(format!("0x{caster:016X}")),
        s(target),
        s(kind.to_string()),
        benilla_ui::script::ScriptValue::Int(i64::from(spell)),
        benilla_ui::script::ScriptValue::Int(i64::from(ms)),
    ];
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event("UNIT_CASTEVENT", args);
        }
    });
}

/// The player's run and swim rates for `GetSpeed`, refreshed as its speeds change, and the
/// `Clickthrough` and `SetAutoloot` switches handed to the pick filter and the loot byte.
fn publish_self(
    me: Query<Ref<crate::net::UnitSpeeds>, With<crate::net::SelfPlayer>>,
    occlusion: Option<Res<crate::target::PickOcclusion>>,
) {
    use benilla_ui::script::octo_mods::superwow::SELF_SPEEDS;
    use std::sync::atomic::Ordering::Relaxed;
    if let (Some(o), Ok(mut p)) = (occlusion.as_deref(), benilla_ui::script::octo_mods::superwow::CURSOR_POINT.lock()) {
        *p = o.point.map(benilla_assets::coords::bevy_to_wow);
    }
    {
        use benilla_ui::script::octo_mods::superwow::{AUTOLOOT, CLICKTHROUGH};
        crate::target::hover::OCTO_CLICKTHROUGH.store(CLICKTHROUGH.load(Relaxed), Relaxed);
        crate::ui_loot::OCTO_AUTOLOOT.store(AUTOLOOT.load(Relaxed), Relaxed);
    }
    let Ok(speeds) = me.single() else { return };
    if speeds.is_changed() {
        SELF_SPEEDS[0].store(speeds.0.run.to_bits(), Relaxed);
        SELF_SPEEDS[1].store(speeds.0.swim.to_bits(), Relaxed);
    }
}

/// SuperWoW's `HealingText`, as the DLL does it: it detours the heal line (`0x62c770`) and the
/// periodic heal tick (`0x627240`) and, with the CVar at 1, floats the bare amount over a healed
/// unit that is not the player, when the healer is the player or one of its pets (`0x5efea0`
/// class 0 or 1). `SubmitWorldText` (`0x6c7840`), colour `0xFF19FF19`, category 2 on a direct
/// crit and 0 otherwise; a periodic tick needs the spell's record, as `0x627240` is only reached
/// with one.
fn healing_text(
    In(ev): In<benilla_protocol::SessionEvent>,
    cvars: Option<Res<crate::cvars::Cvars>>,
    index: Res<crate::net::GuidIndex>,
    self_guid: Res<crate::net::SelfGuid>,
    stores: Query<&mut crate::net::ObjectStore>,
    spells: Option<Res<crate::ui_action::Spells>>,
    mut text: MessageWriter<crate::combat_text::CombatTextSpawn>,
) {
    use benilla_protocol::messages::PeriodicTick;
    use benilla_protocol::SessionEvent as E;
    const GREEN: u32 = 0xFF19_FF19;
    if cvars.as_deref().and_then(|c| c.get("HealingText")).map(crate::cvars::record_float) != Some(1.0) {
        return;
    }
    let mut float = |healer: u64, target: u64, amount: u32, crit: bool| {
        if self_guid.0 == Some(target) {
            return;
        }
        let Some(&anchor) = index.0.get(&target) else { return };
        if crate::combat_log::text::classify_source(healer, &index, &self_guid, &stores).is_none() {
            return;
        }
        text.write(crate::combat_text::CombatTextSpawn {
            anchor,
            text: crate::combat_text::TextBody::Literal(amount.to_string()),
            category: if crit { 2 } else { 0 },
            color: Some(GREEN),
        });
    };
    match ev {
        E::SpellHealLog(s) => float(s.healer, s.target, s.amount, s.critical),
        E::PeriodicAuraLog(s) => {
            if !spells.as_deref().is_some_and(|sp| sp.catalog.get(s.spell_id).is_some()) {
                return;
            }
            for tick in &s.ticks {
                if let PeriodicTick::Heal { amount } = *tick {
                    float(s.caster, s.target, amount, false);
                }
            }
        }
        _ => {}
    }
}

/// SuperWoW's `LootSparkle`, as the DLL does it (`0x10001df0`): with the CVar nonzero, a
/// GameObject of `GAMEOBJECT_TYPE_CHEST` (chests, herbs and veins) wears the corpse's
/// `"HARDCODED Loot Art"` (hardcoded effect 4) while
/// - its release is not pending (`0x614f40`, object flag `0x10`),
/// - `GO_FLAG_NO_INTERACT` (`0x10`) is clear,
/// - with `GO_FLAG_INTERACT_COND` (`0x04`) set, its dynamic flags are nonzero (the server's
///   per-viewer activation), and
/// - the lock resolver (`0x5f83d0`) finds no unmet lock, or matched an opener the player knows
///   (the profession, even below the skill the node asks).
///
/// Re-judged as an object changes and, for the player's own skills and spells, every half second.
#[allow(clippy::too_many_arguments)]
fn loot_sparkle(
    cvars: Option<Res<crate::cvars::Cvars>>,
    visuals: Option<Res<crate::creature_anim::spell_visual::SpellVisuals>>,
    gos: Query<(
        Entity,
        &crate::net::ObjectStore,
        &crate::net::NetEntity,
        Has<crate::net::ReleasePending>,
        Option<&crate::go_anim::GoAnim>,
    )>,
    changed: Query<
        (),
        Or<(
            Changed<crate::net::ObjectStore>,
            Added<crate::net::ReleasePending>,
            Changed<crate::go_anim::GoAnim>,
        )>,
    >,
    me: Query<&crate::net::ObjectStore, With<crate::net::SelfPlayer>>,
    inputs: crate::target::lock::GoLockInputs,
    actions: Option<Res<crate::ui_action::PlayerActions>>,
    time: Res<Time>,
    mut fx: MessageWriter<crate::creature_anim::spell_visual::SpellKitFx>,
    mut armed: Local<bevy::ecs::entity::EntityHashSet>,
    mut next_sweep: Local<f32>,
) {
    use crate::target::lock::LockOutcome;
    const GO_TYPE_CHEST: i32 = 3;
    let Some(visuals) = visuals else { return };
    let on = cvars.as_deref().and_then(|c| c.get("LootSparkle")).map_or(true, |v| crate::cvars::record_float(v) as i32 != 0);
    let now = time.elapsed_secs();
    let due = now >= *next_sweep
        || !changed.is_empty()
        || cvars.as_ref().is_some_and(|c| c.is_changed())
        || visuals.is_changed()
        || inputs.templates.is_changed();
    if !due {
        return;
    }
    *next_sweep = now + 0.5;
    let me = me.single().ok();
    let openers: &[u32] = actions.as_deref().map_or(&[], |a| &a.openers);
    for (entity, store, net, pending, anim) in &gos {
        if net.kind != benilla_protocol::EntityKind::GameObject {
            continue;
        }
        let f = &store.0;
        let show = on
            && f.gameobject_type_id() == GO_TYPE_CHEST
            && !pending
            && f.gameobject_flags() & 0x10 == 0
            && (f.gameobject_flags() & 0x04 == 0 || f.gameobject_dynamic_flags() != 0)
            && {
                let lock = inputs.templates.of(f).map_or(0, |t| t.lock_id);
                let slots = inputs.locks.as_deref().and_then(|l| l.0.slots(lock)).filter(|_| lock != 0);
                match slots {
                    None => true,
                    Some(slots) => {
                        let mut matched = None;
                        let facts = crate::target::lock::go_facts(Some((store, crate::go_anim::go_state(anim, store))));
                        let outcome = crate::target::lock::resolve_lock(
                            slots,
                            openers,
                            inputs.spells.as_deref(),
                            inputs.skill_lines.as_ref().map(|s| &s.catalog),
                            me,
                            &inputs.objects,
                            facts,
                            &mut matched,
                        );
                        !matches!(outcome, LockOutcome::Unmet) || matched.is_some()
                    }
                }
            };
        let flip = if show { armed.insert(entity) } else { armed.remove(&entity) };
        if flip {
            if let Some(ev) = crate::creature_anim::spell_visual::octo_loot_sparkle(entity, show, &visuals) {
                fx.write(ev);
            }
        }
    }
    armed.retain(|e| gos.contains(*e));
}

/// The world reads SuperWoW's functions answer at the call: `UnitPosition`, `CursorPosition`
/// and `GetMapPositionWorldLoc`'s ground.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct SuperwowLive<'w, 's> {
    relations: crate::target::RelationWorld<'w, 's>,
    index: Option<Res<'w, crate::net::GuidIndex>>,
    transforms: Query<'w, 's, &'static Transform, With<crate::net::Guid>>,
    player: Option<Res<'w, crate::player::Player>>,
    occlusion: Option<Res<'w, crate::target::PickOcclusion>>,
    heights: benilla_world::world_point::TerrainHeights<'w>,
    stores: Query<'w, 's, &'static crate::net::ObjectStore>,
}

impl crate::script_calls::live::LiveFamily for SuperwowLive<'_, '_> {
    fn answer(&mut self, ask: &mut benilla_ui::script::live::LiveAsk<'_>) -> bool {
        use benilla_assets::coords::{bevy_to_wow, wow_to_bevy};
        use benilla_ui::script::octo_mods::superwow::{
            CanAssistUnit, CursorWorldPoint, DruidMana, GroundHeight, LocalMarkable, OwnerFields, UnitHeld, UnitWorldPosition, WeaponTempEnchants,
        };
        ask.answer(|q: &UnitWorldPosition| {
            // `0x10007e40`: the player's and the unit's objects held, and `CanAssist 0x6066f0`.
            let rel = self.relations.get();
            let me = self.relations.me()?;
            let unit = self.relations.unit(q.0)?;
            if !rel.can_assist(&me, &unit) {
                return None;
            }
            let at = if self.relations.me_guid() == Some(q.0) {
                self.player.as_deref()?.pos
            } else {
                let entity = *self.index.as_deref()?.0.get(&q.0)?;
                self.transforms.get(entity).ok()?.translation
            };
            Some(bevy_to_wow(at))
        }) || ask.answer(|q: &CanAssistUnit| {
            let rel = self.relations.get();
            Some(match (self.relations.me(), self.relations.unit(q.0)) {
                (Some(me), Some(unit)) => rel.can_assist(&me, &unit),
                _ => false,
            })
        }) || ask.answer(|q: &WeaponTempEnchants| {
            let entity = *self.index.as_deref()?.0.get(&q.0)?;
            let f = &self.stores.get(entity).ok()?.0;
            (f.object_type() == Some(benilla_protocol::messages::ObjectType::Player)).then(|| {
                [15u8, 16].map(|slot| f.player_visible_item_enchant(slot, 1).unwrap_or(0))
            })
        }) || ask.answer(|q: &DruidMana| {
            const CLASS_DRUID: u8 = 11;
            if self.relations.me_guid() != Some(q.0) {
                return None;
            }
            let entity = *self.index.as_deref()?.0.get(&q.0)?;
            let f = &self.stores.get(entity).ok()?.0;
            (f.unit_class() == Some(CLASS_DRUID))
                .then(|| [f.unit_power(0).unwrap_or(0), f.unit_max_power(0).unwrap_or(0)])
        }) || ask.answer(|q: &OwnerFields| {
            let entity = *self.index.as_deref()?.0.get(&q.0)?;
            let f = &self.stores.get(entity).ok()?.0;
            Some([
                f.unit_charmed_by().unwrap_or(0),
                f.unit_created_by().unwrap_or(0),
                f.unit_summon().unwrap_or(0),
            ])
        }) || ask.answer(|q: &LocalMarkable| {
            let rel = self.relations.get();
            Some(match (self.relations.me(), self.relations.unit(q.0)) {
                (Some(me), Some(unit)) => !unit.is_player || unit.guid == me.guid || rel.can_cooperate(&me, &unit),
                _ => false,
            })
        }) || ask.answer(|q: &UnitHeld| Some(self.index.as_deref().is_some_and(|i| i.0.contains_key(&q.0))))
            || ask.answer(|_: &CursorWorldPoint| self.occlusion.as_deref()?.point.map(bevy_to_wow))
            || ask.answer(|q: &GroundHeight| self.heights.under(wow_to_bevy([q.0, q.1, 0.0])))
    }
}

/// `CombatLogAdd`'s lines: the combat log file's through its shared handle, the raw log's through
/// this mod's own (`Logs\\WoWRawCombatLog.txt`, opened at the first raw line).
fn combat_log_adds(
    logs: Option<Res<crate::ui_chat::logging::ChatLogFiles>>,
    mut raw: Local<Option<std::fs::File>>,
) {
    use std::io::Write as _;
    let lines = match benilla_ui::script::octo_mods::superwow::COMBAT_LOG_ADDS.lock() {
        Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
        _ => return,
    };
    for (to_raw, line) in lines {
        if !to_raw {
            if let Some(logs) = logs.as_deref() {
                logs.add_combat_line(&line);
            }
            continue;
        }
        if raw.is_none() {
            let Some(dir) = crate::local_state::logs_dir() else { continue };
            *raw = std::fs::create_dir_all(&dir)
                .and_then(|()| {
                    std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(dir.join("WoWRawCombatLog.txt"))
                })
                .ok();
        }
        if let Some(file) = raw.as_mut() {
            let _ = writeln!(file, "{}  {line}", crate::ui_chat::logging::stamp());
        }
    }
}

/// `SetRaidTarget(unit, index, 1)`'s local marks onto the board: the unit's old icon cleared, the
/// new one set (an index outside 1-8 only clears), and one RAID_TARGET_UPDATE.
fn apply_local_marks(group: Option<ResMut<crate::ui_party::GroupState>>) {
    let marks = match benilla_ui::script::octo_mods::superwow::LOCAL_MARKS.lock() {
        Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
        _ => return,
    };
    let Some(mut group) = group else { return };
    for (guid, index) in marks {
        let old = group.raid_target_index(guid);
        let new = (1..=8).contains(&index).then(|| (index - 1) as u8);
        match (old, new) {
            (_, Some(icon)) => {
                if old > 0 {
                    group.apply_raid_target(old - 1, 0);
                }
                group.apply_raid_target_update(icon, guid);
            }
            (0, None) => {
                let keep = group.raid_targets[0];
                group.apply_raid_target_update(0, keep);
            }
            (old, None) => group.apply_raid_target_update(old - 1, 0),
        }
    }
}
