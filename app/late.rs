//! What the sound, flight map and console functions ask the app, the flight tables, the end of a
//! mod's plays, and `AppendLogToFile` (`console/Shell.cpp`).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_assets::{find_loose_or_chain, LooseFiles, LooseOpen};
use benilla_formats::ItemGesture;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::console::{self, CommandsNow};
use benilla_ui::script::octo_mods::classicapi::sound::{
    self as ui_sound, ItemKitNow, KitNamedNow, KitNow, SoundFileNow, VocalKitNow,
};
use benilla_ui::script::octo_mods::classicapi::taxi::{self, Slot, SlotsNow};
use benilla_ui::script::TaxiNodeType;

use crate::console::ConsoleCommandApp;
use crate::net::{ObjectStore, SelfPlayer};
use crate::query_cache::Ask;

/// Past every id of `TaxiPath.dbc`.
const PATH_IDS: std::ops::Range<u32> = 1..20_000;

/// The lines of `Enum.Vocalerrorsounds`.
const VOCAL_LINES: u32 = 68;

/// The sound catalog's ids and names. The calls' host holds the catalog to write, so what it
/// answers here is a copy, as with the speech.
static KITS: OnceLock<(HashSet<u32>, HashSet<String>)> = OnceLock::new();
/// The player's race's error speech, by sex and line.
static LINES: Mutex<[Vec<Option<u32>>; 2]> = Mutex::new([Vec::new(), Vec::new()]);

/// The file store, for the same reason: the patch chain and the loose files read before it.
static STORE: Mutex<Option<(Arc<Mutex<benilla_formats::Chain>>, LooseFiles)>> = Mutex::new(None);

fn seat_sounds(
    assets: Option<Res<benilla_assets::WorldAssets>>,
    kits: Option<Res<crate::sound::SoundKits>>,
    speech: Option<Res<crate::sound::VocalSpeech>>,
) {
    if let Some(assets) = assets {
        let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
        let loose = assets.loose();
        if store.as_ref().is_none_or(|(_, l)| l.addons != loose.addons) {
            *store = Some((assets.chain.clone(), loose.clone()));
        }
    }
    if let Some(kits) = kits.filter(|_| KITS.get().is_none()) {
        let _ = KITS.set(kits.octo_all());
    }
    if let Some(speech) = speech.filter(|s| s.is_changed()) {
        let row = |sex| (0..VOCAL_LINES).map(|l| speech.octo_kit(sex, l)).collect();
        *LINES.lock().unwrap_or_else(|e| e.into_inner()) = [row(0), row(1)];
    }
}

#[derive(SystemParam)]
pub(crate) struct LateLive<'w, 's> {
    items: Option<Res<'w, crate::items::Items>>,
    displays: Option<Res<'w, crate::entities::ItemDisplays>>,
    groups: Option<Res<'w, crate::sound::ItemSounds>>,
    me: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
    routes: Option<Res<'w, crate::ui_taxi::TaxiRouteCache>>,
    commands: Option<Res<'w, crate::console::ConsoleCommands>>,
}

impl LateLive<'_, '_> {
    pub(crate) fn answer(&self, ask: &mut LiveAsk<'_>) -> bool {
        ask.answer(|q: &KitNow| Some(KITS.get()?.0.contains(&q.0)))
            || ask.answer(|q: &KitNamedNow| Some(KITS.get()?.1.contains(&q.0.to_ascii_lowercase())))
            || ask.answer(|q: &SoundFileNow| {
                let store = STORE.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let (chain, loose) = store?;
                Some(find_loose_or_chain(&chain, &loose, &q.0, LooseOpen::Index).is_some())
            })
            || ask.answer(|q: &ItemKitNow| Some(self.item_kit(q.0, q.1)))
            || ask.answer(|q: &VocalKitNow| {
                let sex = self.me.single().ok().and_then(|s| s.0.unit_gender()).unwrap_or(0);
                let lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
                Some(lines.get(usize::from(sex != 0))?.get(q.0 as usize).copied().flatten())
            })
            || ask.answer(|_: &SlotsNow| {
                let (current, slots) = crate::ui_taxi::octo_slots(self.routes.as_deref()?);
                let slot = |s: crate::ui_taxi::OctoTaxiSlot| Slot {
                    node: s.node,
                    state: match s.view.node_type {
                        TaxiNodeType::Current => 0,
                        TaxiNodeType::Reachable => 1,
                        _ => 2,
                    },
                    name: s.view.name,
                    pos: s.view.pos,
                    route: s.chain,
                };
                Some((current, slots.into_iter().map(slot).collect()))
            })
            || ask.answer(|_: &CommandsNow| {
                let row = |(name, help, category): (&str, Option<&str>, u8)| {
                    (name.to_string(), help.unwrap_or_default().to_string(), u32::from(category), false)
                };
                Some(self.commands.as_deref()?.octo_all().map(row).collect())
            })
    }

    /// The kit of an item's gesture. The close of a bag has no group column in this client.
    fn item_kit(&self, item: u32, kind: u32) -> Option<u32> {
        let gesture = match kind {
            0 => ItemGesture::Pickup,
            1 => ItemGesture::PutDown,
            2 => ItemGesture::Use,
            _ => return None,
        };
        let display = self.items.as_deref()?.template(item, 0, Ask::Read)?.display_info_id;
        let group = self.displays.as_deref()?.catalog.get(display)?.group_sounds;
        self.groups.as_deref()?.0.kit(group, gesture)
    }
}

pub(crate) fn build(app: &mut App) {
    let _ = crate::sound::OCTO_OPEN.set(ui_sound::opening);
    let _ = console::LOG.set(|line| info!("console: {line}"));
    app.add_systems(Update, (seat_sounds, seat_taxi_tables));
    app.add_systems(Last, seat_playing);
    app.console_command_in_call(
        "AppendLogToFile",
        5,
        Some("Appends the console's lines to a file: AppendLogToFile [file] [lines]"),
        |_, args| vec![append_log(args)],
    );
}

/// Tell the interface which of its plays are still heard, while it waits on any.
fn seat_playing(out: Option<NonSend<crate::sound::SoundOutput>>) {
    if !ui_sound::any_playing() {
        return;
    }
    match out {
        Some(out) => ui_sound::seat_playing(crate::sound::octo_live(&out)),
        None => ui_sound::seat_playing(std::iter::empty()),
    }
}

/// Hand the flight functions the client's flight tables, once.
fn seat_taxi_tables(assets: Option<Res<benilla_assets::WorldAssets>>, mut done: Local<bool>) {
    use benilla_assets::LockRecover;
    if *done {
        return;
    }
    let Some(assets) = assets else { return };
    *done = true;
    let mut chain = assets.chain.lock_recover();
    let (Ok(nodes), Ok(paths), Ok(points)) = (
        benilla_formats::load_taxi_nodes(&mut chain),
        benilla_formats::load_taxi_paths(&mut chain),
        benilla_formats::load_taxi_path_nodes(&mut chain),
    ) else {
        return;
    };
    drop(chain);
    let mut rows: Vec<taxi::Node> = nodes
        .rows()
        .map(|n| taxi::Node {
            id: n.id,
            map: n.map_id,
            pos: n.pos,
            name: n.name.clone(),
            horde: n.mount_horde != 0,
            alliance: n.mount_alliance != 0,
        })
        .collect();
    rows.sort_by_key(|n| n.id);
    let hops = PATH_IDS
        .filter_map(|id| paths.get(id))
        .map(|p| taxi::Path { id: p.id, from: p.from, to: p.to, cost: p.cost })
        .collect();
    let points = points
        .paths()
        .map(|(id, run)| (id, run.iter().map(|p| (p.map_id, p.pos)).collect()))
        .collect();
    taxi::set_tables(taxi::Tables { nodes: rows, paths: hops, points });
}

/// `AppendLogToFile [file] [lines]`: the console's last lines at the end of a file of the client's
/// own `Logs` folder, whatever folders the name has kept below it.
fn append_log(args: &str) -> String {
    use std::io::Write;
    let mut words = args.split_whitespace();
    let name = words.next().map_or_else(
        || {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            let (c, _) = benilla_ui::civil::local(now.map_or(0, |d| d.as_secs() as i64));
            format!(
                "ConsoleLogs\\Log{:04}{:02}{:02}_{:02}{:02}{:02}.txt",
                c.year, c.month, c.day, c.hour, c.min, c.sec
            )
        },
        str::to_string,
    );
    let lines = console::lines();
    let wanted = words.next().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0);
    let lines = &lines[lines.len().saturating_sub(wanted.unwrap_or(usize::MAX))..];
    let parts: Vec<&str> = name.split(['\\', '/']).filter(|p| !p.is_empty() && *p != ".").collect();
    let safe = parts.iter().all(|p| *p != ".." && !p.contains(':'));
    let path = crate::local_state::logs_dir().filter(|_| safe && !parts.is_empty());
    let Some(path) = path.map(|d| parts.iter().fold(d, |d, p| d.join(p))) else {
        return format!("AppendLogToFile: could not open {name}");
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return format!("AppendLogToFile: could not open {name}");
    };
    let text: String = lines.iter().map(|l| format!("{l}\r\n")).collect();
    match file.write_all(text.as_bytes()) {
        Ok(()) => format!("AppendLogToFile: wrote {} line(s) to {name}", lines.len()),
        Err(_) => format!("AppendLogToFile: could not write {name}"),
    }
}
