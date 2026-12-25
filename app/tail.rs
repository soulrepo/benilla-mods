//! What `ui/tail.rs` asks the app.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use benilla_ui::script::live::LiveAsk;
use benilla_ui::script::octo_mods::classicapi::tail::{
    ArmExemptNow, CastRangeNow, Field, ItemDataNow, LevelSpellsNow, ObjectRecordNow, PoiNow, RitualNow,
    SpellCooldownNow, CursorMark, CursorOver, AUTO_LOOT, HELD, PLATE_SIZE, TEMP_CVARS,
};

use crate::net::{GuidIndex, ObjectStore, SelfPlayer};
use crate::query_cache::Ask;
use crate::spell::cast_target::CastTargeting;

/// The classes a 1.12 row may name; a wider mask is junk data upstream drops.
const VALID_CLASSES: u32 = 0b101_1101_1111;
/// `SPELL_ATTR_HIDDEN_CLIENTSIDE`.
const HIDDEN: u32 = 0x80;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, (held_keys, switches));
    crate::ui_chat::OCTO_LINE_ARGS.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut f) = crate::cvars::OCTO_TEMP_VALUES.write() {
        *f = Some(|name| TEMP_CVARS.lock().ok()?.as_ref()?.get(&name.to_ascii_lowercase()).cloned());
    }
}

/// The binding names of the keys held down, for `IsKeyDown`.
fn held_keys(
    input: Option<Res<ButtonInput<KeyCode>>>,
    layout: Option<Res<crate::bindings::LayoutNames>>,
) {
    let (Some(input), Some(layout)) = (input, layout) else { return };
    if !input.is_changed() {
        return;
    }
    if let Ok(mut held) = HELD.lock() {
        let held = held.get_or_insert_default();
        held.clear();
        held.extend(input.get_pressed().filter_map(|&k| crate::bindings::chord::walk_name(k, &layout)));
    }
}

/// What the interface switches in the engine: the auto-loot default and the plates' size.
fn switches(
    cfg: Option<ResMut<crate::ui_loot::LootConfig>>,
    cvars: Option<Res<crate::cvars::Cvars>>,
    mut over: Local<bool>,
) {
    use std::sync::atomic::Ordering::Relaxed;
    let size = PLATE_SIZE.load(Relaxed);
    if crate::vplates::OCTO_PLATE_SIZE.load(Relaxed) != size {
        crate::vplates::OCTO_PLATE_SIZE.store(size, Relaxed);
    }
    let want = AUTO_LOOT.load(Relaxed);
    if want < 0 && !*over {
        return;
    }
    let (Some(mut cfg), Some(cvars)) = (cfg, cvars) else { return };
    *over = want >= 0;
    let on = if want >= 0 { want != 0 } else { cvars.flag("autoLootDefault").unwrap_or(false) };
    if cfg.auto_loot != on {
        cfg.auto_loot = on;
    }
}

#[derive(SystemParam)]
pub(crate) struct TailLive<'w, 's> {
    items: Option<Res<'w, crate::items::Items>>,
    displays: Option<Res<'w, crate::entities::ItemDisplays>>,
    spells: Option<Res<'w, crate::ui_action::Spells>>,
    mods: Option<Res<'w, crate::spell::SpellModifiers>>,
    lines: Option<Res<'w, crate::ui_spellbook::SkillLines>>,
    talents: Option<Res<'w, crate::ui_talent::Talents>>,
    cooldowns: Option<Res<'w, crate::spell::Cooldowns>>,
    pet: Option<Res<'w, crate::ui_pet::PetBar>>,
    objects: Option<Res<'w, crate::go_templates::GameObjectTemplates>>,
    poi: Option<Res<'w, crate::poi_marker::PoiMarker>>,
    index: Option<Res<'w, GuidIndex>>,
    me: Query<'w, 's, &'static ObjectStore, With<SelfPlayer>>,
    stores: Query<'w, 's, &'static ObjectStore>,
    cast: CastTargeting<'w, 's>,
    cursor: crate::target::cursor_mode::CursorInputs<'w, 's>,
    kinds: Query<'w, 's, &'static crate::net::NetEntity>,
}

impl TailLive<'_, '_> {
    pub(crate) fn answer(&self, ask: &mut LiveAsk<'_>) -> bool {
        ask.answer(|q: &ItemDataNow| Some(self.item_data(q.0)))
            || ask.answer(|q: &ArmExemptNow| self.exempt(q))
            || ask.answer(|q: &CastRangeNow| Some(self.cast_range(q)))
            || ask.answer(|q: &SpellCooldownNow| Some(self.on_global(q).unwrap_or(false)))
            || ask.answer(|_: &PoiNow| {
                let p = self.poi.as_deref()?.poi.as_ref();
                Some(p.map(|p| (p.name.clone(), p.icon, p.pos[0], p.pos[1], p.continent_id, p.flags)))
            })
            || ask.answer(|q: &LevelSpellsNow| Some(self.level_spells(q.0).unwrap_or_default()))
            || ask.answer(|_: &RitualNow| Some(self.ritual().unwrap_or(false)))
            || ask.answer(|q: &CursorOver| self.cursor_over(q.0))
            || ask.answer(|q: &ObjectRecordNow| Some(self.objects.as_deref()?.octo_record(q.0)))
    }

    fn item_data(&self, id: u32) -> Option<Vec<(&'static str, Field)>> {
        let i = self.items.as_deref()?.template(id, 0, Ask::Read)?;
        let n = |v: u32| Field::Num(v.into());
        let s = |v: i32| Field::Num(v.into());
        let mut damages = [(0.0f32, 0.0f32, 0u32); 5];
        damages[0] = (i.dmg_min, i.dmg_max, i.dmg_type);
        let rest = i.damages.iter().skip(usize::from(i.dmg_max > 0.0));
        for (slot, d) in damages.iter_mut().skip(1).zip(rest) {
            *slot = (d.min, d.max, d.school);
        }
        let list = |f: &dyn Fn(&(f32, f32, u32)) -> f64| Field::List(damages.iter().map(f).collect());
        let spells = i.spells.iter().map(|p| {
            vec![
                ("id", f64::from(p.spell_id)),
                ("trigger", f64::from(p.trigger)),
                ("charges", f64::from(p.charges)),
                ("cooldown", f64::from(p.cooldown_ms as u32)),
                ("category", f64::from(p.category)),
                ("categoryCooldown", f64::from(p.category_cooldown_ms as u32)),
            ]
        });
        let mut out = vec![
            ("name", Field::Text(i.name.clone())),
            ("displayInfoID", n(i.display_info_id)),
            ("quality", n(i.quality)),
            ("classID", n(i.class)),
            ("subclassID", n(i.subclass)),
            ("inventoryType", n(i.inventory_type)),
            ("bindType", n(i.bonding)),
            ("flags", n(i.flags)),
            ("maxStackSize", n(i.stackable)),
            ("maxCount", n(i.max_count)),
            ("containerSlots", n(i.container_slots)),
            ("bagFamily", n(i.bag_family)),
            ("buyPrice", n(i.buy_price)),
            ("sellPrice", n(i.sell_price)),
            ("itemLevel", n(i.item_level)),
            ("requiredLevel", n(i.required_level)),
            ("requiredSkill", n(i.required_skill)),
            ("requiredSkillRank", n(i.required_skill_rank)),
            ("requiredSpell", n(i.required_spell)),
            ("requiredHonorRank", n(i.required_honor_rank)),
            ("requiredCityRank", n(i.required_city_rank)),
            ("requiredFaction", n(i.required_rep_faction)),
            ("requiredFactionRank", n(i.required_rep_rank)),
            ("allowableClass", s(i.allowable_class)),
            ("allowableRace", s(i.allowable_race)),
            ("armor", n(i.armor)),
            ("block", n(i.block)),
            ("maxDurability", n(i.max_durability)),
            ("stats", Field::Map(i.stats.iter().map(|&(k, v)| (k, v.into())).collect())),
            ("resistanceHoly", s(i.resistances[0])),
            ("resistanceFire", s(i.resistances[1])),
            ("resistanceNature", s(i.resistances[2])),
            ("resistanceFrost", s(i.resistances[3])),
            ("resistanceShadow", s(i.resistances[4])),
            ("resistanceArcane", s(i.resistances[5])),
            ("damageMin", list(&|d| d.0.into())),
            ("damageMax", list(&|d| d.1.into())),
            ("damageType", list(&|d| d.2.into())),
            ("delay", n(i.delay_ms)),
            ("ammoType", n(i.ammo_type)),
            ("rangedModRange", Field::Num(i.ranged_mod_range.into())),
            ("spells", Field::Rows(spells.collect())),
            ("lockID", n(i.lock_id)),
            ("itemSet", n(i.item_set)),
            ("pageText", n(i.page_text)),
            ("pageMaterial", n(i.page_material)),
            ("languageID", n(i.language_id)),
            ("startQuest", n(i.start_quest)),
            ("material", s(i.material as i32)),
            ("sheath", n(i.sheath)),
            ("randomProperty", s(i.random_property as i32)),
            ("area", n(i.area)),
            ("map", n(i.map)),
        ];
        if !i.description.is_empty() {
            out.push(("description", Field::Text(i.description.clone())));
        }
        if let Some(u) = &i.use_spell {
            out.push(("useSpellID", n(u.spell_id)));
        }
        let icon = self.displays.as_deref().and_then(|d| d.catalog.get(i.display_info_id)?.icon.clone());
        if let Some(icon) = icon {
            out.push(("icon", Field::Text(icon)));
        }
        Some(out)
    }

    fn exempt(&self, q: &ArmExemptNow) -> Option<bool> {
        let catalog = &self.spells.as_deref()?.catalog;
        let (cast, me) = (catalog.get(q.0)?, &self.me.single().ok()?.0);
        let scan = |ty: u32| benilla_formats::cc_exemption(cast, me.unit_aura_ids(), ty, |id| catalog.get(id)).exempt;
        Some(q.1.iter().copied().any(scan))
    }

    fn cast_range(&self, q: &CastRangeNow) -> Option<bool> {
        let spells = self.spells.as_deref()?;
        let mods = self.mods.as_deref()?;
        let d = spells.catalog.get(q.spell)?;
        let pet = self.pet.as_deref().map(|p| p.spells.pet_guid).filter(|&g| g != 0);
        // A spell aimed at the pet compares with the pet, whatever the unit asked about.
        let mask = crate::spell::range_check::precheck_mask(d);
        let aims_at_pet = d.effect_implicit_target_a.contains(&5) && mask & 0x2 == 0;
        let unit = if aims_at_pet { pet? } else { q.unit };
        let ctx = if q.pet { self.cast.context_for_caster(pet?, Some(unit))? } else { self.cast.context_at_guid(unit) };
        ctx.rel.target_store?;
        let row = spells.ranges.get(d.range_index);
        let (min, max) = mods
            .min_max_range(d, row, ctx.range.caster, benilla_formats::RangeTargets::default())
            .unwrap_or((0.0, 0.0));
        let eps = 2f32.powi(-22);
        if min.abs() < eps && max.abs() < eps {
            return None;
        }
        ctx.range.self_pos.zip(ctx.range.target_pos)?;
        let near = || ctx.range.refusal(d, row, mods).is_none();
        if aims_at_pet {
            return Some(near());
        }
        // The compare runs only where a relation the spell names admits the unit.
        let mut compared = None;
        let is_self = ctx.selection_guid == ctx.self_guid;
        crate::spell::range_check::passes_range_precheck(d, &ctx.rel, is_self, || *compared.insert(near()));
        compared
    }

    /// Whether the cooldown a spell has now is a global one of its own category.
    fn on_global(&self, q: &SpellCooldownNow) -> Option<bool> {
        let list = if q.pet { &self.pet.as_deref()?.cooldowns } else { self.cooldowns.as_deref()? };
        let d = self.spells.as_deref()?.catalog.get(q.spell)?;
        let now = list.info(q.spell, 0, Some(d), std::time::Instant::now());
        Some(now.duration_ms != 0 && list.octo_history().iter().any(|r| {
            r.gcd_category == d.start_recovery_category && r.gcd_ms == now.duration_ms && r.recovery_start == now.start
        }))
    }

    fn level_spells(&self, level: u32) -> Option<Vec<u32>> {
        let store = self.me.single().ok()?;
        let (race, class) = store.race_class();
        if race == 0 || class == 0 {
            return None;
        }
        let level = if level == 0 { store.0.unit_level()? } else { level };
        let (race_bit, class_bit) = (1u32 << (race - 1), 1u32 << (class - 1));
        let catalog = &self.spells.as_deref()?.catalog;
        let talents = &self.talents.as_deref()?.catalog;
        let ranks: std::collections::HashSet<u32> = (1..=11)
            .flat_map(|c| talents.tabs_for_class(1, c))
            .flat_map(|t| talents.talents_in_tab(t.id))
            .flat_map(|t| t.ranks)
            .collect();
        let mut out = Vec::new();
        for (spell, races, classes, not_races, not_classes) in self.lines.as_deref()?.catalog.octo_ability_rows() {
            let class_spell = classes & !VALID_CLASSES == 0 && classes & class_bit != 0;
            let racial = classes == 0 && races != 0;
            if not_classes & class_bit != 0
                || not_races & race_bit != 0
                || (races != 0 && races & race_bit == 0)
                || !(class_spell || racial)
                || ranks.contains(&spell)
                || out.contains(&spell)
            {
                continue;
            }
            if catalog.get(spell).is_some_and(|d| d.base_level == level && d.attributes & HIDDEN == 0) {
                out.push(spell);
            }
        }
        Some(out)
    }

    fn cursor_over(&self, guid: u64) -> Option<CursorMark> {
        use crate::target::cursor_mode::CursorKind as K;
        let entity = *self.index.as_deref()?.0.get(&guid)?;
        let kind = self.kinds.get(entity).ok()?.kind;
        let c = super::soft::classify_one(&self.cursor, entity, guid, kind);
        let interact = !matches!(c.kind, K::Point | K::Attack | K::Cast);
        Some(CursorMark {
            stem: c.stem(),
            interact,
            now: interact && !c.unable,
            pointer: c.kind == K::Point,
            object: kind == benilla_protocol::EntityKind::GameObject,
        })
    }

    fn ritual(&self) -> Option<bool> {
        use benilla_protocol::messages::ObjectType;
        let me = &self.me.single().ok()?.0;
        if me.unit_channel_spell() == 0 {
            return Some(false);
        }
        let guid = me.unit_channel_object()?;
        let object = self.stores.get(*self.index.as_deref()?.0.get(&guid)?).ok()?;
        let mine = self.cast.context().self_guid;
        Some(object.0.object_type() == Some(ObjectType::GameObject) && object.0.gameobject_created_by() != mine)
    }
}
