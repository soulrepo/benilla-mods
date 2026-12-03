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
        .net_handler(K::CastResult, cast_event)
        .net_handler(K::ChannelStart, cast_event);
    if let Some(home) = crate::local_state::home() {
        set_imports_dir(home.join("Imports"));
    }
    app.add_systems(Update, (seat_spell_table, publish_raid_marks, publish_tracked, mirror_cvars, publish_self));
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
    // `NameplateMotion` 0 ("Overlap") leaves plates on their own points; 1-3 spread them with the
    // reference's solver (2 and 3, SuperAPI's "Smart" and "Compact", have no published algorithm).
    if let Some(m) = changed("NameplateMotion") {
        crate::vplates::OCTO_PLATE_SPREAD.store(m != 0.0, Relaxed);
    }
    // `BackgroundSound`: keep the audio playing while the window is unfocused, the same knob as
    // `Sound_EnableSoundWhenGameIsInBG`.
    if let Some(b) = changed("BackgroundSound") {
        if let Some(mut sound) = sound {
            sound.background_sound = b != 0.0;
        }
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

/// SuperWoW's `UNIT_CASTEVENT(casterGuid, targetGuid, event, spellId, castDurationMs)` for every
/// unit's cast: "START" at a cast's start, "CAST" when it goes off, "FAIL" when it fails, and
/// "CHANNEL" when our channel starts. Guids are "0x" and 16 hex digits.
fn cast_event(
    In(ev): In<benilla_protocol::SessionEvent>,
    me: Res<crate::net::SelfGuid>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let (caster, target, kind, spell, ms) = match ev {
        E::SpellStart { caster, spell_id, cast_time_ms, target, .. } => {
            (caster, target.unwrap_or(0), "START", spell_id, cast_time_ms)
        }
        E::SpellGo { caster, spell_id, target, go_target, .. } => {
            (caster, target.or(go_target).unwrap_or(0), "CAST", spell_id, 0)
        }
        E::SpellFailedOther { caster, spell_id } => (caster, 0, "FAIL", spell_id, 0),
        E::CastResult { spell_id, success: false, .. } => {
            (me.0.unwrap_or(0), 0, "FAIL", spell_id, 0)
        }
        E::ChannelStart { spell_id, duration_ms } => {
            (me.0.unwrap_or(0), 0, "CHANNEL", spell_id, duration_ms)
        }
        _ => return,
    };
    if caster == 0 {
        return;
    }
    let guid = |g: u64| benilla_ui::script::ScriptValue::Str(format!("0x{g:016X}"));
    let args = vec![
        guid(caster),
        guid(target),
        benilla_ui::script::ScriptValue::Str(kind.to_string()),
        benilla_ui::script::ScriptValue::Int(i64::from(spell)),
        benilla_ui::script::ScriptValue::Int(i64::from(ms)),
    ];
    vm.run(|script| {
        if let Some(script) = script {
            script.fire_event("UNIT_CASTEVENT", args);
        }
    });
}

/// The player's run and swim rates for `GetSpeed`, and the two weapons' temporary enchantment
/// ids (item field 25) for `GetWeaponEnchantID`, refreshed when the player or an item changes.
fn publish_self(
    me: Query<(Ref<crate::net::ObjectStore>, Ref<crate::net::UnitSpeeds>), With<crate::net::SelfPlayer>>,
    changed_items: Query<(), Changed<crate::net::ObjectStore>>,
    objects: Query<(&crate::net::Guid, &crate::net::ObjectStore)>,
) {
    use benilla_ui::script::octo_mods::superwow::{SELF_SPEEDS, WEAPON_TEMP_ENCHANT};
    use std::sync::atomic::Ordering::Relaxed;
    let Ok((store, speeds)) = me.single() else { return };
    if speeds.is_changed() {
        SELF_SPEEDS[0].store(speeds.0.run.to_bits(), Relaxed);
        SELF_SPEEDS[1].store(speeds.0.swim.to_bits(), Relaxed);
    }
    if changed_items.is_empty() {
        return;
    }
    let hands = [store.0.player_inv_slot(15).unwrap_or(0), store.0.player_inv_slot(16).unwrap_or(0)];
    let mut ids = [0u32; 2];
    if hands != [0, 0] {
        for (guid, s) in &objects {
            if let Some(h) = hands.iter().position(|g| *g != 0 && *g == guid.0) {
                ids[h] = s.0.raw_fields().find(|(i, _)| *i == 25).map_or(0, |(_, v)| v);
            }
        }
    }
    for (slot, id) in WEAPON_TEMP_ENCHANT.iter().zip(ids) {
        slot.store(id, Relaxed);
    }
}
