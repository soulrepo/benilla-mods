//! ClassicAPI's app half: the data its Lua functions read that only the app holds.

use std::collections::HashMap;

use bevy::prelude::*;

use benilla_ui::script::octo_mods::classicapi::spell::{set_spells, EffectInfo, SpellRow};

mod auras;
mod bonus;
mod friends;
mod casts;
mod combatfile;
mod combatlog;
mod late;
mod last;
mod players;
mod tail;
mod loads;
mod loot;
mod more;
mod options;
mod plates;
mod player;
mod soft;
mod totems;
mod factions;
mod cursor_cast;
mod quests;
mod questlinks;
mod lockout;
mod spellinfo;
mod usable;
mod charcvars;
mod stats;
mod sysinfo;
mod tradelinks;
mod unitevents;
mod gear;
mod group;
mod inputevents;
mod loothistory;

pub(crate) use spellinfo::ClassicapiLive;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, seat_bodies.after(crate::ui_script::UiPaint));
    app.add_systems(Update, (seat_spell_table, seat_creature_tables, seat_subclass_flags, seat_enchants, seat_map_tables, publish_spell_bonus, publish_facing));
    combatlog::build(app);
    // ClassicAPI's own embedded addon (!!!ClassicAPI: its Util, FrameXML, Menu and Settings Lua).
    let embed = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods/classicapi/embed/AddOns"));
    if let Ok(mut roots) = crate::ui_script::addons::OCTO_ADDON_ROOTS.lock() {
        roots.push(embed);
    }
    // Its embedded textures (Interface\Common\MinimalCheckbox and the rest), ahead of the install.
    let textures = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../mods/classicapi/embed/Textures"));
    if let Ok(mut roots) = benilla_assets::OCTO_LOOSE_ROOTS.lock() {
        roots.push(textures);
    }
    casts::build(app);
    late::build(app);
    tail::build(app);
    last::build(app);
    players::build(app);
    loot::build(app);
    options::build(app);
    app.init_resource::<soft::SoftTargets>();
    soft::build(app);
    combatfile::build(app);
    player::build(app);
    totems::build(app);
    factions::build(app);
    cursor_cast::build(app);
    quests::build(app);
    charcvars::build(app);
    stats::build(app);
    loads::build(app);
    questlinks::build(app);
    sysinfo::build(app);
    lockout::build(app);
    auras::build(app);
    plates::build(app);
    unitevents::build(app);
    gear::build(app);
    group::build(app);
    friends::build(app);
    inputevents::build(app);
    loothistory::build(app);
    if let Ok(mut h) = crate::ui_action::reactive::OCTO_REACTIVE_REFRESHED.write() {
        *h = Some(|usable| {
            *benilla_ui::script::octo_mods::classicapi::spell::REACTIVE_USABLE.lock().unwrap() = usable.to_vec();
        });
    }
}

/// Hand `GetSpellInfo` the client's Spell.dbc, once, when the spell catalogs have loaded.
fn seat_spell_table(spells: Option<Res<crate::ui_action::Spells>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(spells) = spells else { return };
    let rows: HashMap<u32, SpellRow> = spells
        .catalog
        .iter()
        .map(|(id, d)| {
            let row = SpellRow {
                name: d.name.clone(),
                rank: d.rank.clone().unwrap_or_default(),
                icon: d.icon.clone(),
                cast_ms: spells.cast_times.get(d.casting_time_index).map(|c| c.base_ms.max(0)),
                range: spells.ranges.get(d.range_index).map(|r| (r.min, r.max)),
                reagents: d.reagents.iter().filter(|r| r.0 != 0).copied().collect(),
                attributes: d.attributes,
                attributes_ex2: d.attributes_ex2,
                interrupt_flags: d.interrupt_flags,
                created: d.effect_item_type,
                dispel: d.dispel,
                school_mask: 1 << d.school.min(6),
                power: (d.power_type, d.mana_cost, d.mana_cost_pct),
                active_icon: d.active_icon.clone(),
                mount: d.effect_apply_aura.contains(&78),
                effects: d.effects,
                targets_a: d.effect_implicit_target_a,
                targets_b: d.effect_implicit_target_b,
                levels: (d.spell_level, d.base_level, d.max_level),
                base_radius: d
                    .effect_radius_index
                    .iter()
                    .filter_map(|&i| spells.radii.get(i).map(|r| r.radius))
                    .reduce(f32::max),
                auras: std::array::from_fn(|i| {
                    (
                        d.effect_apply_aura[i],
                        d.effect_misc_value[i],
                        d.effect_base_points[i].saturating_add(d.effect_base_dice[i]),
                    )
                }),
                effect_mechanics: d.effect_mechanic,
                effect_info: std::array::from_fn(|i| EffectInfo {
                    effect: d.effects[i],
                    aura: d.effect_apply_aura[i],
                    base_points: d.effect_base_points[i],
                    base_dice: d.effect_base_dice[i],
                    die_sides: d.effect_die_sides[i],
                    points_per_level: d.effect_real_points_per_level[i],
                    // A float column the catalog holds as its bits.
                    dice_per_level: f32::from_bits(d.effect_dice_per_level[i] as u32),
                    misc_value: d.effect_misc_value[i],
                }),
                prevention_type: d.prevention_type,
                trigger_spells: d.effect_trigger_spell,
                family: (d.spell_family, d.spell_family_flags),
                mechanic: d.mechanic,
                equipped: (
                    d.equipped_item_class,
                    d.equipped_item_subclass_mask,
                    d.equipped_item_inventory_type_mask,
                ),
            };
            (id, row)
        })
        .collect();
    set_spells(rows);
    *done = true;
}

/// Hand C_Map's zone reads `WorldMapArea.dbc`, `WorldMapOverlay.dbc` and the `AreaTable.dbc`
/// rows they join, once, when the area table has loaded.
fn seat_map_tables(
    assets: Option<Res<benilla_assets::WorldAssets>>,
    areas: Option<Res<crate::area::AreaTableRes>>,
    maps: Option<Res<benilla_assets::MapCatalogRes>>,
    mut done: Local<bool>,
) {
    use benilla_ui::script::octo_mods::classicapi::map;
    use benilla_assets::LockRecover;
    if *done {
        return;
    }
    let (Some(assets), Some(areas), Some(maps)) = (assets, areas, maps) else { return };
    *done = true;
    let (loaded, triggers) = {
        let mut chain = assets.chain.lock_recover();
        (
            (
                benilla_formats::load_world_map_area_catalog(&mut chain),
                benilla_formats::load_world_map_overlay_catalog(&mut chain),
            ),
            benilla_formats::load_area_trigger_catalog(&mut chain).ok(),
        )
    };
    let (Ok(wma), Ok(wmo)) = loaded else { return };
    let rows: Vec<map::MapRow> = wma
        .iter()
        .map(|(id, a)| map::MapRow {
            id,
            map_id: a.map_id,
            area_id: a.area_id,
            name: a.name.clone(),
            loc: (a.loc_left, a.loc_right, a.loc_top, a.loc_bottom),
        })
        .collect();
    let mut overlays = Vec::new();
    for r in &rows {
        for o in wmo.for_area(r.id) {
            overlays.push(map::OverlayRow {
                id: overlays.len() as u32 + 1,
                wma: r.id,
                area_ids: o.area_id,
                map_point: (o.map_point_x, o.map_point_y),
                texture: o.texture_name.clone(),
                size: (o.texture_width, o.texture_height),
                offset: (o.offset_x, o.offset_y),
                hit: (o.hit_rect_top, o.hit_rect_left, o.hit_rect_bottom, o.hit_rect_right),
            });
        }
    }
    let area_order: Vec<u32> = areas.0.rows_in_order().map(|(id, _)| id).collect();
    let areas = areas
        .0
        .rows_in_order()
        .map(|(id, a)| {
            (id, map::AreaRow {
                name: a.name.clone(),
                explore_bit: a.explore_flag,
                exploration_level: a.exploration_level,
            })
        })
        .collect();
    let chain = assets.chain.clone();
    let read = Box::new(move |path: &str| chain.lock_recover().read(path).ok());
    let chain = assets.chain.clone();
    let exists = Box::new(move |path: &str| chain.lock_recover().contains(path));
    // Map.dbc ids run well under 1000 in 1.12.
    let maps = (0..2000u32)
        .filter(|&id| maps.0.has_row(id))
        .map(|id| {
            let name = maps.0.name(id).unwrap_or_default().to_string();
            (id, (name, maps.0.instance_type(id).map_or(-1, |t| t as i32)))
        })
        .collect();
    let mut triggers: Vec<map::TriggerRow> = triggers
        .map(|c| {
            (0..2000u32)
                .flat_map(|m| c.on_map(m).iter())
                .map(|t| map::TriggerRow {
                    id: t.id,
                    map_id: t.map_id,
                    pos: t.position,
                    radius: t.radius,
                    size: t.box_size,
                    yaw: t.box_yaw,
                })
                .collect()
        })
        .unwrap_or_default();
    triggers.sort_by_key(|t| t.id);
    let decode = Box::new(|blp: &[u8]| {
        let (w, h, rgba) = benilla_formats::blp_to_rgba(blp).ok()?;
        Some((w, h, rgba.chunks_exact(4).map(|p| p[3]).collect()))
    });
    map::set_map_tables(map::MapTables { rows, overlays, areas, area_order, read, exists, maps, triggers, decode });
}

/// Hand the bag search `ItemSubClass.dbc`'s `Flags`, once.
/// Hand `C_Item.GetEnchantInfo` the enchant rows, once, when the catalog has loaded.
fn seat_enchants(enchants: Option<Res<crate::items::Enchants>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(e) = enchants else { return };
    let rows = e.0.iter_named().map(|(id, name, fx)| (id, (name.to_string(), fx))).collect();
    benilla_ui::script::octo_mods::classicapi::items::set_enchants(rows);
    *done = true;
}

fn seat_subclass_flags(
    sub: Option<Res<crate::ui_items::ItemSubClasses>>,
    classes: Option<Res<crate::ui_items::ItemClasses>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let (Some(sub), Some(classes)) = (sub, classes) else { return };
    let class_names = (0..=20u32)
        .filter_map(|c| classes.0.name(c).map(|n| (c, n.to_string())))
        .collect();
    let sub_names = (0..=20u32)
        .flat_map(|class| sub.0.subclasses_of(class).into_iter().map(move |s| (class, s)))
        .map(|(class, s)| {
            let name = sub.0.name(class, s).or(sub.0.display_name(class, s)).unwrap_or("");
            ((class, s), name.to_string())
        })
        .collect();
    benilla_ui::script::octo_mods::classicapi::items::set_class_names(class_names, sub_names);
    let flags = (0..=20u32)
        .flat_map(|class| sub.0.subclasses_of(class).into_iter().map(move |s| (class, s)))
        .map(|(class, s)| ((class, s), sub.0.flags(class, s)))
        .collect();
    benilla_ui::script::octo_mods::classicapi::items::set_subclass_flags(flags);
    *done = true;
}

/// A display for each character look a script asked for.
fn seat_bodies(
    races: Option<Res<crate::chr_classes::ChrRaceTable>>,
    creatures: Option<ResMut<crate::entities::Creatures>>,
    mut done: Local<usize>,
) {
    use benilla_ui::script::octo_mods::classicapi::modelscene::{BODIES, FIRST_BODY};
    let (Some(races), Some(mut creatures), Ok(bodies)) = (races, creatures, BODIES.lock()) else { return };
    for (i, b) in bodies.iter().enumerate().skip(*done) {
        let Some((_, file)) = races.0.names(u32::from(b[0])) else { continue };
        let look = benilla_formats::NpcAppearance {
            race: b[0],
            sex: b[1],
            skin: b[2],
            face: b[3],
            hair_style: b[4],
            hair_color: b[5],
            facial_hair: b[6],
            equipment: [0; 10],
            bake_name: None,
        };
        creatures.octo_add_body(FIRST_BODY + i as u32, file, look);
    }
    *done = bodies.len();
}

/// Hand `C_CreatureInfo` the client's ChrRaces (with each race's side) and ChrClasses, once.
fn seat_creature_tables(
    races: Option<Res<crate::chr_classes::ChrRaceTable>>,
    classes: Option<Res<crate::chr_classes::ChrClassTable>>,
    teams: Option<Res<crate::chr_classes::RacePvpTeams>>,
    mut done: Local<bool>,
) {
    use benilla_ui::script::octo_mods::classicapi::creature::{set_tables, Class, Race};
    if *done {
        return;
    }
    let (Some(races), Some(classes)) = (races, classes) else { return };
    let mut race_rows: Vec<Race> = races
        .0
        .names_by_id()
        .filter_map(|(id, name)| {
            let (_, file) = races.0.names(id)?;
            Some(Race {
                id,
                name: name.to_string(),
                file: file.to_string(),
                group: teams.as_ref().and_then(|t| t.faction_group(id as u8)),
            })
        })
        .collect();
    race_rows.sort_by_key(|r| r.id);
    let mut class_rows: Vec<Class> = classes
        .0
        .names_by_id()
        .filter_map(|(id, name)| {
            Some(Class { id, name: name.to_string(), file: classes.0.file(id)?.to_string() })
        })
        .collect();
    class_rows.sort_by_key(|c| c.id);
    set_tables(race_rows, class_rows);
    *done = true;
}

/// `GetSpellBonusDamage(school)`: the player's `PLAYER_FIELD_MOD_DAMAGE_DONE_POS + NEG` per school,
/// handed to the UI half whenever the player's fields change.
fn publish_spell_bonus(
    me: Query<&crate::net::ObjectStore, (With<crate::net::SelfPlayer>, Changed<crate::net::ObjectStore>)>,
) {
    let Ok(store) = me.single() else { return };
    let f = &store.0;
    let mut bonus = [0i32; 7];
    for (school, b) in bonus.iter_mut().enumerate() {
        let s = school as u8;
        *b = f.player_mod_damage_done_pos(s).unwrap_or(0) + f.player_mod_damage_done_neg(s).unwrap_or(0);
    }
    benilla_ui::script::octo_mods::classicapi::set_spell_bonus(bonus);
    benilla_ui::script::octo_mods::classicapi::set_mounted(f.unit_mount_display_id() != 0);
}

/// `GetPlayerFacing`: the player's heading, each frame.
fn publish_facing(me: Query<&Transform, With<crate::net::SelfPlayer>>) {
    let Ok(tf) = me.single() else { return };
    let f = tf.forward();
    benilla_ui::script::octo_mods::classicapi::set_facing((-f.x).atan2(-f.z).rem_euclid(std::f32::consts::TAU));
}
