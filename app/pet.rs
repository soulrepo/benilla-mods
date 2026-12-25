//! nampower's greater demon autocast (`pet.cpp`, NP_PreserveGreaterDemonAutocast, on by default): a
//! Felguard's, Doomguard's or Infernal's autocast toggles and reaction are kept in their
//! `NP_*AutocastData` CVar (`slot:word,…`, 0-based slots, 3 to 6 the spells and 7 to 9 the
//! reactions) and given back when one becomes the pet again.

use std::collections::BTreeMap;
use std::sync::Mutex;

use benilla_protocol::messages::PetActionEntry;
use benilla_protocol::{SessionEvent, SessionEventKind as K};
use bevy::prelude::*;

use crate::net::{ClientCommand, GuidIndex, NetCommands, ObjectStore};
use crate::ui_pet::{OctoPet, PetBar, OCTO_PET_NOTE};

static NOTES: Mutex<Vec<OctoPet>> = Mutex::new(Vec::new());

pub(crate) fn build(app: &mut App) {
    use crate::net::handlers::NetHandlerApp as _;
    if let Ok(mut h) = OCTO_PET_NOTE.write() {
        *h = Some(|note| {
            if let Ok(mut n) = NOTES.lock() {
                n.push(note);
            }
        });
    }
    // The restore is in the packet that brings the pet, past the client's own handler.
    app.net_handler(K::PetSpells, restore).add_systems(Update, save);
}

/// GetAutocastCvarNameForDisplayId.
fn cvar_of(display_id: u32) -> Option<&'static str> {
    match display_id {
        7970 => Some("NP_FelguardAutocastData"),
        1912 => Some("NP_DoomguardAutocastData"),
        169 => Some("NP_InfernalAutocastData"),
        _ => None,
    }
}

/// The pet's CVar, off its object's display (GetActivePetDisplayId: none with no object).
fn pet_cvar(bar: &PetBar, index: &GuidIndex, stores: &Query<&ObjectStore>) -> Option<&'static str> {
    let unit = index.0.get(&bar.spells.pet_guid)?;
    cvar_of(stores.get(*unit).ok()?.0.unit_displayid()? as u32)
}

type Data = BTreeMap<u32, u32>;

/// ParseAutocastData: a pair that is not two whole numbers is passed over.
fn parse(text: &str) -> Data {
    text.split(',')
        .filter_map(|pair| {
            let (slot, word) = pair.split_once(':')?;
            Some((slot.parse().ok()?, word.parse().ok()?))
        })
        .collect()
}

fn serialize(data: &Data) -> String {
    data.iter().map(|(slot, word)| format!("{slot}:{word}")).collect::<Vec<_>>().join(",")
}

/// SaveGreaterDemonPreferences' edit; whether the slot is one it keeps.
fn keep(data: &mut Data, slot: u32, word: u32) -> bool {
    match slot {
        3..=6 => match word >> 24 {
            0xC1 => {
                data.insert(slot, word);
            }
            0x81 => {
                data.remove(&slot);
            }
            _ => {}
        },
        7..=9 => {
            data.retain(|s, _| !(7..=9).contains(s));
            data.insert(slot, word);
        }
        _ => return false,
    }
    true
}

/// The slot a reaction is kept under (`CGPetInfo_SendPetActionHook`).
fn reaction_slot(word: u32) -> Option<u32> {
    match word {
        0x0600_0002 => Some(7),
        0x0600_0001 => Some(8),
        0x0600_0000 => Some(9),
        _ => None,
    }
}

fn enabled(cvars: &crate::cvars::Cvars) -> bool {
    cvars.flag("NP_PreserveGreaterDemonAutocast").unwrap_or(true)
}

/// What the save reads; the call host holds some of it too, so the two are borrowed in turn.
type SaveReads = (
    Option<Res<'static, PetBar>>,
    Option<Res<'static, GuidIndex>>,
    Query<'static, 'static, &'static ObjectStore>,
    Option<Res<'static, crate::cvars::Cvars>>,
);

fn save(mut vm: crate::script_calls::VmWith<SaveReads>) {
    let notes = match NOTES.lock() {
        Ok(mut n) if !n.is_empty() => std::mem::take(&mut *n),
        _ => return,
    };
    let Some(lua) = edit_line(vm.own(), notes) else { return };
    vm.run(|script| {
        if let Some(script) = script {
            let _ = script.run(&lua);
        }
    });
}

/// The CVar write the noted presses come to, `None` when they keep nothing.
fn edit_line(
    (bar, index, stores, cvars): bevy::ecs::system::SystemParamItem<'_, '_, SaveReads>,
    notes: Vec<OctoPet>,
) -> Option<String> {
    let (bar, index, cvars) = (bar?, index?, cvars?);
    if !enabled(&cvars) || bar.spells.pet_guid == 0 {
        return None;
    }
    let name = pet_cvar(&bar, &index, &stores)?;
    let mut data = parse(cvars.get(name).unwrap_or(""));
    let mut kept = false;
    for note in notes {
        let edit = match note {
            OctoPet::Autocast(slot, word) => Some((slot, word)),
            OctoPet::Reaction(word) => reaction_slot(word).map(|slot| (slot, word)),
            OctoPet::Set => None,
        };
        if let Some((slot, word)) = edit {
            kept |= keep(&mut data, slot, word);
        }
    }
    kept.then(|| format!("SetCVar(\"{name}\",\"{}\")", serialize(&data)))
}

/// CGPetInfo_SetPetHook and RestoreGreaterDemonAutocastPreferences: a new pet's kept words into the
/// bar and out to the server, then PET_BAR_UPDATE.
fn restore(
    In(_): In<SessionEvent>,
    mut bar: ResMut<PetBar>,
    index: Res<GuidIndex>,
    stores: Query<&ObjectStore>,
    cvars: Option<Res<crate::cvars::Cvars>>,
    commands: Res<NetCommands>,
    mut lane: ResMut<crate::field_watch::NoticeLane>,
) {
    let set = NOTES.lock().is_ok_and(|mut n| {
        let before = n.len();
        n.retain(|note| *note != OctoPet::Set);
        n.len() != before
    });
    let Some(cvars) = cvars.filter(|c| set && enabled(c)) else { return };
    let Some(name) = pet_cvar(&bar, &index, &stores) else { return };
    let data = parse(cvars.get(name).unwrap_or(""));
    if data.is_empty() {
        return;
    }
    let pet_guid = bar.spells.pet_guid;
    for (&slot, &packed) in data.range(3..=9) {
        bar.spells.bar[slot as usize] = PetActionEntry::from(packed);
        let command = if slot >= 7 {
            bar.spells.state = (bar.spells.state & 0xFFFF_FF00) | (packed & 0x00FF_FFFF);
            ClientCommand::PetAction { pet_guid, packed, target_guid: 0 }
        } else {
            ClientCommand::PetSetAction { pet_guid, entries: vec![(slot, packed)] }
        };
        let _ = commands.0.send(command);
    }
    lane.write(crate::field_watch::FieldNotice::Global { id: crate::field_watch::id::PET_BAR_UPDATE });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kept_words_round_trip_and_a_bad_pair_is_passed_over() {
        let data = parse("3:3238015000,x:1,7:100663298,9:,:4");
        assert_eq!(data.len(), 2);
        assert_eq!(serialize(&data), "3:3238015000,7:100663298");
        assert!(parse("0").is_empty(), "0, an older default");
    }

    #[test]
    fn a_toggle_off_drops_its_slot_and_one_reaction_is_kept() {
        let mut data = Data::new();
        assert!(keep(&mut data, 3, 0xC100_4A2F));
        assert!(keep(&mut data, 7, 0x0600_0002));
        assert!(keep(&mut data, 9, 0x0600_0000));
        assert_eq!(data.keys().copied().collect::<Vec<_>>(), [3, 9]);
        assert!(keep(&mut data, 3, 0x8100_4A2F));
        assert_eq!(serialize(&data), "9:100663296");
        assert!(!keep(&mut data, 0, 0xC100_0001), "the command slots are not kept");
    }
}
