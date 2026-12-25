//! ClassicAPI (<https://github.com/brues-code/ClassicAPI>): the later clients' API brought back to
//! 1.12. Built from what the installed addons actually call (`octo/octo survey`), not the whole
//! DLL. grom's benilla-octo `script/compat/classic_api/` is the reference.

pub mod auras;
pub mod aura_rules;
pub mod bindings;
pub mod combatfile;
pub mod creature;
pub mod encoding;
pub mod friends;
pub mod group;
pub mod links;
pub mod loads;
pub mod loot;
pub mod map;
pub mod memory;
pub mod message_frame;
pub mod modelpane;
pub mod modelscene;
mod apidoc;
mod stringutil;
pub mod tts;
pub mod more;
pub mod newitems;
pub mod player;
pub mod reputation;
pub mod soft;
mod bars;
pub mod spell;
pub mod spellchecks;
pub mod items;
pub mod stats;
pub mod sysinfo;
pub mod tradelinks;
pub mod units2;
pub mod widgets;
pub mod widgets3;
pub mod shapes;
pub mod talents;
pub mod sound;
pub mod last;
pub mod players;
pub mod prof;
pub mod tail;
pub mod taxi;
pub mod console;

use mlua::{Lua, MultiValue, Value};

use crate::script::Model;

/// The Lua half, run in this order once per in-game VM, after the stock surface.
const CHUNKS: &[(&str, &str)] = &[
    ("lua51.lua", include_str!("lua/lua51.lua")),
    ("strings.lua", include_str!("lua/strings.lua")),
    ("namespaces.lua", include_str!("lua/namespaces.lua")),
    ("items.lua", include_str!("lua/items.lua")),
    ("capi_data.lua", include_str!("lua/capi_data.lua")),
    ("capi_enums.lua", include_str!("lua/capi_enums.lua")),
    ("ref_enums.lua", include_str!("lua/ref_enums.lua")),
    ("mixins.lua", include_str!("lua/mixins.lua")),
    ("compat.lua", include_str!("lua/compat.lua")),
    ("callbacks.lua", include_str!("lua/callbacks.lua")),
    ("templates.lua", include_str!("lua/templates.lua")),
    ("scrollbox.lua", include_str!("lua/scrollbox.lua")),
    ("menu.lua", include_str!("lua/menu.lua")),
    ("ref_math.lua", include_str!("lua/ref_math.lua")),
    ("ref_pixel.lua", include_str!("lua/ref_pixel.lua")),
    ("ref_pools.lua", include_str!("lua/ref_pools.lua")),
    ("ref_color.lua", include_str!("lua/ref_color.lua")),
    ("ref_tables.lua", include_str!("lua/ref_tables.lua")),
    ("ref_strings.lua", include_str!("lua/ref_strings.lua")),
    ("ref_textures.lua", include_str!("lua/ref_textures.lua")),
    ("ref_time.lua", include_str!("lua/ref_time.lua")),
    ("ref_functions.lua", include_str!("lua/ref_functions.lua")),
    ("ref_constants.lua", include_str!("lua/ref_constants.lua")),
    ("ref_geometry.lua", include_str!("lua/ref_geometry.lua")),
    ("ref_formatting.lua", include_str!("lua/ref_formatting.lua")),
    ("ref_frames.lua", include_str!("lua/ref_frames.lua")),
    ("ref_continuables.lua", include_str!("lua/ref_continuables.lua")),
    ("ref_vector2d.lua", include_str!("lua/ref_vector2d.lua")),
    ("ref_print.lua", include_str!("lua/ref_print.lua")),
    ("ref_numbers.lua", include_str!("lua/ref_numbers.lua")),
    ("ref_duration.lua", include_str!("lua/ref_duration.lua")),
    ("ref_data.lua", include_str!("lua/ref_data.lua")),
    ("ref_group.lua", include_str!("lua/ref_group.lua")),
    ("talents.lua", include_str!("lua/talents.lua")),
    ("ref_item.lua", include_str!("lua/ref_item.lua")),
    ("ref_container.lua", include_str!("lua/ref_container.lua")),
    ("ref_itemutil.lua", include_str!("lua/ref_itemutil.lua")),
    ("ref_stat_names.lua", include_str!("lua/ref_stat_names.lua")),
    ("ref_interface_options.lua", include_str!("lua/ref_interface_options.lua")),
    ("ref_cast_duration.lua", include_str!("lua/ref_cast_duration.lua")),
    ("ref_class.lua", include_str!("lua/ref_class.lua")),
    ("ref_state.lua", include_str!("lua/ref_state.lua")),
    ("ref_player_info.lua", include_str!("lua/ref_player_info.lua")),
    ("ref_unit_misc.lua", include_str!("lua/ref_unit_misc.lua")),
    ("ref_action_bar.lua", include_str!("lua/ref_action_bar.lua")),
    ("ref_input.lua", include_str!("lua/ref_input.lua")),
    ("bindings.lua", include_str!("lua/bindings.lua")),
    ("ref_social.lua", include_str!("lua/ref_social.lua")),
    ("ref_quest.lua", include_str!("lua/ref_quest.lua")),
    ("ref_autocomplete.lua", include_str!("lua/ref_autocomplete.lua")),
    ("ref_player_util.lua", include_str!("lua/ref_player_util.lua")),
    ("ref_animation.lua", include_str!("lua/ref_animation.lua")),
    ("ref_widgets_region.lua", include_str!("lua/ref_widgets_region.lua")),
    ("ref_widgets_flags.lua", include_str!("lua/ref_widgets_flags.lua")),
    ("ref_widgets_kinds.lua", include_str!("lua/ref_widgets_kinds.lua")),
    ("ref_widgets_intrinsic.lua", include_str!("lua/ref_widgets_intrinsic.lua")),
    ("ref_widgets_cooldown.lua", include_str!("lua/ref_widgets_cooldown.lua")),
    ("ref_widgets_templates.lua", include_str!("lua/ref_widgets_templates.lua")),
    ("ref_icons.lua", include_str!("lua/ref_icons.lua")),
    ("ref_macros.lua", include_str!("lua/ref_macros.lua")),
    ("macro_display.lua", include_str!("lua/macro_display.lua")),

    ("timer.lua", include_str!("lua/timer.lua")),
    ("unit.lua", include_str!("lua/unit.lua")),
    ("attributes.lua", include_str!("lua/attributes.lua")),
    ("combatlog.lua", include_str!("lua/combatlog.lua")),
    ("casts.lua", include_str!("lua/casts.lua")),
    ("late.lua", include_str!("lua/late.lua")),
    ("loothistory.lua", include_str!("lua/loothistory.lua")),
    ("dressup.lua", include_str!("lua/dressup.lua")),
    ("apis.lua", include_str!("lua/apis.lua")),
    ("curves.lua", include_str!("lua/curves.lua")),
    ("maps.lua", include_str!("lua/maps.lua")),
    ("sort.lua", include_str!("lua/sort.lua")),
    ("soft.lua", include_str!("lua/soft.lua")),
    ("damagemeter.lua", include_str!("lua/damagemeter.lua")),
    ("chatclass.lua", include_str!("lua/chatclass.lua")),
    ("basics.lua", include_str!("lua/basics.lua")),
    ("basics2.lua", include_str!("lua/basics2.lua")),
    ("basics3.lua", include_str!("lua/basics3.lua")),
    ("totems.lua", include_str!("lua/totems.lua")),
    ("unitevents.lua", include_str!("lua/unitevents.lua")),
    ("group.lua", include_str!("lua/group.lua")),
    ("quests.lua", include_str!("lua/quests.lua")),
    ("tradelinks.lua", include_str!("lua/tradelinks.lua")),
    ("calls.lua", include_str!("lua/calls.lua")),
    ("capi_natives.lua", include_str!("lua/capi_natives.lua")),
    ("more.lua", include_str!("lua/more.lua")),
    ("more2.lua", include_str!("lua/more2.lua")),
    ("widgets3.lua", include_str!("lua/widgets3.lua")),
    ("modelpane.lua", include_str!("lua/modelpane.lua")),
    ("regions.lua", include_str!("lua/regions.lua")),
    ("shapes.lua", include_str!("lua/shapes.lua")),
    ("scene_data.lua", include_str!("lua/scene_data.lua")),
    ("late2.lua", include_str!("lua/late2.lua")),
    ("tail.lua", include_str!("lua/tail.lua")),
    ("last.lua", include_str!("lua/last.lua")),
    ("bars.lua", include_str!("lua/bars.lua")),
    ("last2.lua", include_str!("lua/last2.lua")),
    ("modelscene.lua", include_str!("lua/modelscene.lua")),
    ("gamepad.lua", include_str!("lua/gamepad.lua")),
];

static SPELL_BONUS: std::sync::RwLock<[i32; 7]> = std::sync::RwLock::new([0; 7]);

static FACING: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The player's heading (radians, 0 north, counter-clockwise), from the app half.
pub fn set_facing(f: f32) {
    FACING.store(f.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

static MOUNTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the player rides a mount (`UNIT_FIELD_MOUNTDISPLAYID`), from the app half.
pub fn set_mounted(on: bool) {
    MOUNTED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The player's spell damage bonus per school, physical first (the app half).
pub fn set_spell_bonus(bonus: [i32; 7]) {
    if let Ok(mut b) = SPELL_BONUS.write() {
        *b = bonus;
    }
}

/// The login screens' VM (`glue.lua`).
pub(crate) fn install_glue(lua: &Lua) -> mlua::Result<()> {
    // One glue build per login screen: the first is the launch's.
    static BUILDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let first = BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0;
    lua.load(include_str!("lua/glue.lua")).set_name("@classicapi\\glue.lua").exec()?;
    let glue: mlua::Table = lua.globals().get("C_Glue")?;
    glue.set("IsFirstLoadThisSession", lua.create_function(move |_, ()| Ok(first))?)
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    crate::script::glue::octo_add_events(&[
        "VOICE_CHAT_TTS_PLAYBACK_STARTED", "VOICE_CHAT_TTS_PLAYBACK_FINISHED", "VOICE_CHAT_TTS_PLAYBACK_FAILED",
        "VOICE_CHAT_TTS_SPEAK_TEXT_UPDATE", "VOICE_CHAT_TTS_VOICES_UPDATE",
        "GAME_PAD_CONNECTED", "GAME_PAD_DISCONNECTED", "GAME_PAD_CONFIGS_CHANGED", "GAME_PAD_POWER_CHANGED",
        "GAME_PAD_ACTIVE_CHANGED", "GAME_PAD_ALLOW_HOVER_EVENTS_WITH_FREE_LOOK_CHANGED",
        "GAMEPAD_POSSESS_BAR_OVERRIDE_CHANGED", "GAMEPAD_STANCE_BAR_OVERRIDE_CHANGED",
        "PLAYER_AVG_ITEM_LEVEL_UPDATE", "TRADE_SKILL_FILTER_UPDATE", "AUCTION_MULTISELL_START", "AUCTION_MULTISELL_UPDATE", "AUCTION_MULTISELL_FAILURE",
        "FACTION_STANDING_CHANGED", "PLAYER_LEVEL_CHANGED", "SOUNDKIT_FINISHED",
        "PVP_TIMER_UPDATE", "SELF_RES_SPELL_CHANGED", "PLAYER_STARTED_TURNING", "PLAYER_STOPPED_TURNING",
        "COMBO_TARGET_CHANGED", "DYNAMIC_GOSSIP_POI_UPDATED", "LEARNED_SPELL_IN_SKILL_LINE",
        "QUEST_DATA_LOAD_RESULT",
        "CLASSICAPI_COMBAT_LOG_RAW", "COMBAT_LOG_EVENT_UNFILTERED", "COMBAT_LOG_EVENT",
        "ACTION_RANGE_CHECK_UPDATE", "PLAYER_SWING", "PLAYER_SWING_RANGE_UPDATE", "LOOT_SCAN_COMPLETED", "SETTINGS_LOADED", "SETTINGS_PANEL_OPEN",
        "CLASSICAPI_CAST_RAW", "UNIT_SPELLCAST_START", "UNIT_SPELLCAST_STOP",
        "UNIT_SPELLCAST_FAILED", "UNIT_SPELLCAST_FAILED_QUIET", "UNIT_SPELLCAST_INTERRUPTED", "UNIT_SPELLCAST_DELAYED",
        "UNIT_SPELLCAST_SUCCEEDED", "UNIT_SPELLCAST_CHANNEL_START", "UNIT_SPELLCAST_CHANNEL_STOP",
        "UNIT_SPELLCAST_CHANNEL_UPDATE", "UNIT_SPELLCAST_INTERRUPTIBLE",
        "UNIT_SPELLCAST_NOT_INTERRUPTIBLE", "UNIT_SPELLCAST_SENT",
        "PLAYER_SOFT_INTERACT_CHANGED", "PLAYER_SOFT_ENEMY_CHANGED", "PLAYER_SOFT_FRIEND_CHANGED",
        "CLASSICAPI_TOTEM", "GLOBAL_REGION_MOUSE_DOWN", "GLOBAL_REGION_MOUSE_UP", "QUEST_QUERY_COMPLETE", "CLASSICAPI_SCHOOL_LOCK", "PLAYER_TOTEM_UPDATE", "EQUIPMENT_SETS_CHANGED", "EQUIPMENT_SWAP_PENDING", "EQUIPMENT_SWAP_FINISHED",
        "DAMAGE_METER_COMBAT_SESSION_UPDATED", "DAMAGE_METER_CURRENT_SESSION_UPDATED", "DAMAGE_METER_RESET",
        "UNIT_AURA_DELTA", "INVENTORY_SEARCH_UPDATE", "BAG_SLOT_FLAGS_UPDATED", "BANK_BAG_SLOT_FLAGS_UPDATED",
        "UPDATE_SPELL_TARGET_ITEM_CONTEXT", "ENCHANT_SPELL_SELECTED", "PLAYER_DATA_LOAD_RESULT",
        "PREVIEW_TALENT_POINTS_CHANGED",
        "ITEM_DATA_LOAD_RESULT", "GET_ITEM_INFO_RECEIVED", "CREATURE_DATA_LOAD_RESULT",
        "GAMEOBJECT_DATA_LOAD_RESULT", "SPELL_DATA_LOAD_RESULT", "INSTANCE_ENCOUNTER_ENGAGE_UNIT", "USER_WAYPOINT_UPDATED",
        "NAME_PLATE_CREATED", "NAME_PLATE_UNIT_ADDED", "NAME_PLATE_UNIT_REMOVED",
        "UNIT_POWER_UPDATE", "UNIT_POWER_FREQUENT", "UNIT_MAXPOWER", "UNIT_CONNECTION",
        "UNIT_AREA_CHANGED", "UNIT_TARGET", "UNIT_SPELL_HASTE",
        "UNIT_IN_RANGE_UPDATE", "UNIT_DISTANCE_CHECK_UPDATE", "UNIT_VISIBILITY_CHANGED",
        "CLASSICAPI_QUEST_ACCEPTED", "QUEST_ACCEPTED", "QUEST_REMOVED", "QUEST_TURNED_IN",
        "PLAYER_EQUIPMENT_CHANGED", "UPDATE_INVENTORY_DURABILITY", "WEAPON_SLOT_CHANGED",
        "WEAPON_ENCHANT_CHANGED", "BAG_UPDATE_DELAYED", "BAG_NEW_ITEMS_UPDATED",
        "PLAYER_STARTED_MOVING", "PLAYER_STOPPED_MOVING", "PLAYER_STARTED_LOOKING", "PLAYER_STOPPED_LOOKING",
        "GLOBAL_MOUSE_DOWN", "GLOBAL_MOUSE_UP", "PLAYER_MOUNT_DISPLAY_CHANGED", "HEARTHSTONE_BOUND",
        "MAP_EXPLORATION_UPDATED", "UI_SCALE_CHANGED", "ACTION_USABLE_CHANGED", "INCOMING_RESURRECT_CHANGED",
        "SPELL_ACTIVATION_OVERLAY_GLOW_SHOW", "SPELL_ACTIVATION_OVERLAY_GLOW_HIDE",
        "SPELL_ACTIVATION_OVERLAY_SHOW", "SPELL_ACTIVATION_OVERLAY_HIDE", "LOSS_OF_CONTROL_ADDED", "LOSS_OF_CONTROL_UPDATE",
        "PLAYER_IN_COMBAT_CHANGED", "UPDATE_SHAPESHIFT_FORM", "MODIFIER_STATE_CHANGED",
        "CLASSICAPI_LOOT_RAW", "LOOT_HISTORY_FULL_UPDATE", "LOOT_HISTORY_ROLL_CHANGED", "LOOT_HISTORY_ROLL_COMPLETE",
        "LOOT_HISTORY_AUTO_SHOW",
        "CLASSICAPI_GUID_EVENT", "WEAR_EQUIPMENT_SET", "CURSOR_CHANGED",
        "UNIT_TARGETABLE_CHANGED", "UNIT_SPELLCAST_RETICLE_TARGET", "UNIT_SPELLCAST_RETICLE_CLEAR",
        "UPDATE_CHAT_COLOR_NAME_BY_CLASS", "ADDONS_UNLOADING", "PLAYER_SOFT_TARGET_INTERACTION",
        "UI_MODEL_SCENE_INFO_UPDATED", "INPUT_DEVICE_INTERFACE_TRANSITION",
        "GROUP_JOINED", "GROUP_FORMED", "GROUP_LEFT", "GROUP_ROSTER_UPDATE",
    ]);
    let g = lua.globals();
    // coroutine: ClassicAPI's coroutine/Library.cpp, 5.1's six functions over the client's 5.0
    // threads, which 1.12.1 links but opens no library for (the VM half is a core patch).
    let co = lua.create_table()?;
    for (name, f) in mlua::benilla_lua::coroutine_library() {
        co.set(name, lua.create_native(name, f)?)?;
    }
    g.set("coroutine", co)?;
    // newproxy, table.freeze and table.isfrozen (baselib/NewProxy.cpp, table/Freeze.cpp), and
    // 5.1's `#` (luasyntax/Transpile.cpp), which the parser patch compiles as `__benilla_len`.
    let tables: mlua::Table = g.get("table")?;
    for (name, f) in mlua::benilla_lua::octo_library() {
        let f = lua.create_native(name, f)?;
        match name {
            "newproxy" => g.set(name, f)?,
            "len" => {
                g.set("__benilla_len", &f)?;
                g.set("__len", f)?;
            }
            _ => tables.set(name, f)?,
        }
    }
    // __classicapi_fire(event, ...): raise an event to the frames registered for it, from the Lua
    // half (the later clients' events this mod produces in Lua).
    g.set(
        "__classicapi_fire",
        lua.create_function(|lua, (event, args): (String, mlua::Variadic<Value>)| {
            let args = args.into_iter().map(crate::script::tick::octo_script_value).collect();
            crate::script::tick::fire_event_into(lua, &event, args);
            Ok(())
        })?,
    )?;
    // __classicapi_timed(what, f, arg): f(arg) as a span of its own in a span trace, named by the
    // file and line that define f. There only while a trace is recorded.
    if crate::script::span_sink::phase("lua C_Timer").is_some() {
        g.set(
            "__classicapi_timed",
            lua.create_function(|_, (what, f, arg): (String, mlua::Function, Value)| {
                let at = f.info();
                let label = format!(
                    "lua {what} @{}:{} {what}",
                    at.source.unwrap_or_else(|| "?".into()),
                    at.line_defined.unwrap_or(0),
                );
                let _span = crate::script::span_sink::phase(&label);
                f.call::<()>(arg)
            })?,
        )?;
    }
    // __classicapi_fire_entry(event, t, n): raise an event with t[1..n] as its arguments.
    g.set(
        "__classicapi_fire_entry",
        lua.create_function(|lua, (event, t, n): (mlua::String, mlua::Table, i64)| {
            let event = event.to_str()?;
            let heard = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                !model.event_to_frames.of(&event).is_empty()
            };
            if heard {
                let args = (1..=n).map(|i| t.raw_get(i)).collect::<mlua::Result<Vec<Value>>>()?;
                crate::script::tick::octo_fire_event_values(lua, &event, args);
            }
            Ok(())
        })?,
    )?;
    // __classicapi_fire_table(event, t): raise an event whose one argument is the table `t` (a
    // list refilled for every fire, as ACTION_USABLE_CHANGED's).
    g.set(
        "__classicapi_fire_table",
        lua.create_function(|lua, (event, t): (String, mlua::Table)| {
            const KEY: &str = "classicapi.fire_table";
            lua.set_named_registry_value(KEY, t)?;
            crate::script::tick::fire_event_into(lua, &event, vec![crate::script::ScriptValue::Registry(KEY)]);
            Ok(())
        })?,
    )?;
    spell::install(lua)?;
    spellchecks::install(lua)?;
    items::install(lua)?;
    stats::install(lua)?;
    creature::install(lua)?;
    auras::install(lua)?;
    aura_rules::install(lua)?;
    message_frame::install(lua)?;
    loot::install(lua)?;
    encoding::install(lua)?;
    friends::install(lua)?;
    memory::install(lua)?;
    reputation::install(lua)?;
    soft::install(lua)?;
    bars::install(lua)?;
    combatfile::install(lua)?;
    player::install(lua)?;
    units2::install(lua)?;
    units2::install_tokens(lua)?;
    bindings::install(lua)?;
    links::install(lua)?;
    tradelinks::install(lua)?;
    loads::install(lua)?;
    sysinfo::install(lua)?;
    talents::install(lua)?;
    map::install(lua)?;
    newitems::install(lua)?;
    group::install(lua)?;
    more::install(lua)?;
    // __classicapi_item_class(itemID) -> classID, subClassID, inventoryType, itemLevel, maxCount,
    // quality, off the item template cache; asks
    // for an uncached one, as GetItemInfo does.
    g.set(
        "__classicapi_item_class",
        lua.create_function(|lua, id: Value| {
            let id = match id {
                Value::Integer(i) => u32::try_from(i).ok(),
                Value::Number(n) if n >= 0.0 => Some(n as u32),
                _ => None,
            };
            let Some(id) = id.filter(|i| *i != 0) else { return Ok(MultiValue::new()) };
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            match model.item_templates.get(&id).map(|t| {
                [t.class, t.subclass, t.inventory_type, t.item_level, t.max_count, t.quality]
            }) {
                Some(v) => Ok(MultiValue::from_iter(v.into_iter().map(|x| Value::Integer(i64::from(x))))),
                None => {
                    model.item_stat_reads.insert(id);
                    Ok(MultiValue::new())
                }
            }
        })?,
    )?;
    // __classicapi_is_dressable(itemID) -> bool: item/Dressable.cpp's test off the template cache,
    // no load fired (an uncached item is not dressable): an inventory type, or a recipe block
    // (learn spell → create item) whose product has one.
    g.set(
        "__classicapi_is_dressable",
        lua.create_function(|lua, id: u32| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let equippable = |id: u32| model.item_templates.get(&id).is_some_and(|t| t.inventory_type != 0);
            Ok(model.item_templates.get(&id).is_some_and(|t| {
                t.inventory_type != 0
                    || t.spell_lines.iter().filter_map(|l| l.recipe.as_ref()).any(|r| equippable(r.product))
            }))
        })?,
    )?;
    widgets::install(lua)?;
    widgets3::install(lua)?;
    shapes::install(lua)?;
    modelpane::install(lua)?;
    modelscene::install(lua)?;
    tts::install(lua)?;
    apidoc::install(lua)?;
    stringutil::install(lua)?;
    sound::install(lua)?;
    taxi::install(lua)?;
    tail::install(lua)?;
    last::install(lua)?;
    players::install(lua)?;
    prof::install(lua)?;
    console::install(lua)?;
    // __classicapi_propagate_motion(frame, on): the core's motion propagation set.
    g.set(
        "__classicapi_propagate_motion",
        lua.create_function(|lua, (frame, on): (mlua::Table, bool)| {
            let Ok(h) = crate::script::object::frame_handle_of(lua, &frame) else { return Ok(()) };
            let mut model = lua.app_data_mut::<Model>().expect("model app_data");
            if on {
                model.octo_propagate_motion.insert(h);
            } else {
                model.octo_propagate_motion.remove(&h);
            }
            Ok(())
        })?,
    )?;
    // __classicapi_motion_focus(frame): the frame holds the hover, on top or by propagation.
    g.set(
        "__classicapi_motion_focus",
        lua.create_function(|lua, frame: mlua::Table| {
            let Ok(h) = crate::script::object::frame_handle_of(lua, &frame) else { return Ok(false) };
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(model.mouseover == Some(h) || model.octo_motion_foci.contains(&h))
        })?,
    )?;
    // __classicapi_register_cvar(name, default): RegisterCVar outside 1.12's 30-CVar Lua limit
    // (the DLL registers its CVars natively).
    g.set(
        "__classicapi_register_cvar",
        lua.create_function(|lua, (name, value): (String, String)| {
            let before = lua.app_data_ref::<Model>().expect("model").cvar_lua_created;
            let r = lua.globals().get::<mlua::Function>("RegisterCVar")?.call::<()>((name, value));
            lua.app_data_mut::<Model>().expect("model").cvar_lua_created = before;
            r
        })?,
    )?;
    // C_XMLUtil.GetTemplateInfo(name) -> { type, width, height, keyValues, inherits }, nil for
    // no template of that name.
    {
        let xml: mlua::Table = match g.get::<Value>("C_XMLUtil")? {
            Value::Table(t) => t,
            _ => lua.create_table()?,
        };
        xml.set(
            "GetTemplateInfo",
            lua.create_function(|lua, name: String| {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let templates = model.framexml_templates.borrow();
                let levels = templates
                    .inherited_levels(&crate::framexml::Element::default_with_inherits(&name));
                let Some(own) = levels.last() else { return Ok(None) };
                let num = |e: &crate::framexml::Element, k: &str| e.attr(k).and_then(|v| v.parse::<f64>().ok());
                let (mut w, mut h) = (0.0, 0.0);
                for level in &levels {
                    for size in level.children.iter().filter(|c| c.tag.eq_ignore_ascii_case("Size")) {
                        if let Some(x) = num(size, "x") { w = x; }
                        if let Some(y) = num(size, "y") { h = y; }
                        for d in size.children.iter().filter(|c| c.tag.eq_ignore_ascii_case("AbsDimension")) {
                            if let Some(x) = num(d, "x") { w = x; }
                            if let Some(y) = num(d, "y") { h = y; }
                        }
                    }
                }
                let t = lua.create_table()?;
                t.set("type", own.tag.as_str())?;
                t.set("width", w)?;
                t.set("height", h)?;
                // The template's own <KeyValues>, not what it inherits.
                let list = lua.create_table()?;
                let blocks = own.children.iter().filter(|c| c.tag.eq_ignore_ascii_case("KeyValues"));
                for e in blocks.flat_map(|c| &c.children).filter(|e| e.tag.eq_ignore_ascii_case("KeyValue")) {
                    let Some(key) = e.attr("key") else { continue };
                    let row = lua.create_table()?;
                    row.set("key", key)?;
                    row.set("keyType", e.attr("keyType").unwrap_or("string"))?;
                    row.set("type", e.attr("type").unwrap_or("string"))?;
                    row.set("value", e.attr("value").unwrap_or(""))?;
                    list.set(list.raw_len() + 1, row)?;
                }
                t.set("keyValues", list)?;
                if let Some(inh) = own.attr("inherits") {
                    t.set("inherits", inh)?;
                }
                Ok(Some(t))
            })?,
        )?;
        // GetTemplates() -> { { name, type }, … }; DoesTemplateExist(name).
        xml.set(
            "GetTemplates",
            lua.create_function(|lua, ()| {
                let rows = {
                    let model = lua.app_data_ref::<Model>().expect("model app_data");
                    let templates = model.framexml_templates.borrow();
                    templates.octo_all()
                };
                let out = lua.create_table()?;
                for (i, (name, tag)) in rows.into_iter().enumerate() {
                    let row = lua.create_table()?;
                    row.set("name", name)?;
                    row.set("type", tag)?;
                    out.set(i + 1, row)?;
                }
                Ok(out)
            })?,
        )?;
        xml.set(
            "DoesTemplateExist",
            lua.create_function(|lua, name: Value| {
                let name = match &name {
                    Value::String(s) => s.to_string_lossy().to_string(),
                    Value::Integer(n) => n.to_string(),
                    Value::Number(n) => n.to_string(),
                    _ => return Err(mlua::Error::runtime("Usage: C_XMLUtil.DoesTemplateExist(\"name\")")),
                };
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let found = model.framexml_templates.borrow().contains(&name);
                Ok(found)
            })?,
        )?;
        g.set("C_XMLUtil", xml)?;
    }
    // GetPlayerFacing(): the player's heading in radians, 0 north, counter-clockwise.
    g.set(
        "GetPlayerFacing",
        lua.create_function(|_, ()| {
            Ok(f64::from(f32::from_bits(FACING.load(std::sync::atomic::Ordering::Relaxed))))
        })?,
    )?;
    // IsMounted(): the player rides a mount.
    g.set(
        "IsMounted",
        lua.create_function(|_, ()| Ok(MOUNTED.load(std::sync::atomic::Ordering::Relaxed).then_some(true)))?,
    )?;
    // GetSpellBonusDamage(school): school 1 physical .. 7 arcane, off the app's player fields.
    g.set(
        "GetSpellBonusDamage",
        lua.create_function(|_, school: Value| {
            let s = match school {
                Value::Integer(i) => i,
                Value::Number(n) => n as i64,
                _ => 2,
            };
            let bonus = SPELL_BONUS.read().map(|b| *b).unwrap_or([0; 7]);
            Ok(usize::try_from(s - 1).ok().and_then(|i| bonus.get(i).copied()).unwrap_or(0))
        })?,
    )?;
    // GetInventoryItemDurability(slot) -> current, maximum; nothing for an item without.
    g.set(
        "GetInventoryItemDurability",
        lua.create_function(|lua, slot: Value| {
            let slot = match slot {
                Value::Integer(i) => i,
                Value::Number(n) => n as i64,
                _ => return Ok(MultiValue::new()),
            };
            let Ok(slot) = usize::try_from(slot) else { return Ok(MultiValue::new()) };
            let d = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::char_stats::own_inv_view(lua, &model, slot).and_then(|v| v.durability)
            };
            Ok(match d {
                Some((cur, max)) if max > 0 => MultiValue::from_vec(vec![
                    Value::Integer(i64::from(cur)),
                    Value::Integer(i64::from(max)),
                ]),
                _ => MultiValue::new(),
            })
        })?,
    )?;

    // `...` in a file's main chunk: the addon's folder name and its private table, the pair a
    // later client hands each file of an addon. Outside an addon's load, nothing.
    let private: mlua::Table = lua.create_table()?;
    // __classicapi_addon_table(name): that table of a loaded addon.
    let tables = private.clone();
    g.set(
        "__classicapi_addon_table",
        lua.create_function(move |lua, name: String| match tables.raw_get::<Value>(name.as_str())? {
            Value::Table(t) => Ok(t),
            _ => {
                let t = lua.create_table()?;
                tables.raw_set(name, t.clone())?;
                Ok(t)
            }
        })?,
    )?;
    g.set(
        "__benilla_dots",
        lua.create_function(move |lua, ()| {
            let name = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                let name = model.exec_context.borrow().clone();
                name
            };
            let Some(name) = name else {
                return Ok(mlua::MultiValue::new());
            };
            let table: mlua::Table = match private.raw_get::<Value>(name.as_str())? {
                Value::Table(t) => t,
                _ => {
                    let t = lua.create_table()?;
                    private.raw_set(name.as_str(), t.clone())?;
                    t
                }
            };
            Ok(mlua::MultiValue::from_vec(vec![
                Value::String(lua.create_string(&name)?),
                Value::Table(table),
            ]))
        })?,
    )?;

    // C_ChatBubbles.GetAllChatBubbles([includeForbidden]) (chatbubble/Info.cpp): the frames of the
    // engine's active list, a hidden one that is still fading included.
    let bubbles = lua.create_table()?;
    bubbles.set(
        "GetAllChatBubbles",
        lua.create_function(|lua, ()| {
            let ids: Vec<u32> = {
                let mut model = lua.app_data_mut::<Model>().expect("model app_data");
                let frames = crate::script::chat_bubble::octo_active_frames(&model);
                frames.into_iter().map(|h| model.frame_id(h)).collect()
            };
            let t = lua.create_table()?;
            for (i, id) in ids.into_iter().enumerate() {
                t.raw_set(i + 1, crate::script::object::frame_wrapper(lua, id)?)?;
            }
            Ok(t)
        })?,
    )?;
    g.set("C_ChatBubbles", bubbles)?;
    // __classicapi_tip_spell(tooltip) -> the spell it was built from; nil for none.
    g.set(
        "__classicapi_tip_spell",
        lua.create_function(|lua, tip: mlua::Table| {
            let h = crate::script::object::frame_handle_of(lua, &tip)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(model.spell_builds.get(&h).map(|b| b.spell_id))
        })?,
    )?;
    // __classicapi_tip_item(tooltip) -> whether it was built from an item, and that item object's
    // GUID string, nil for an item with no object (a link, loot, a merchant's or an auction's).
    g.set(
        "__classicapi_tip_item",
        lua.create_function(|lua, tip: mlua::Table| {
            let h = crate::script::object::frame_handle_of(lua, &tip)?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let build = model.item_builds.get(&h);
            let guid = build.and_then(|b| b.inst.as_ref()).filter(|i| i.object && i.guid != 0);
            Ok((build.is_some(), guid.map(|i| auras::guid_string(i.guid))))
        })?,
    )?;

    // UnitGUID(unit): the unit's guid as "0x" and 16 hex digits, nil for nobody. An unknown token
    // raises as every unit function does.
    g.set(
        "UnitGUID",
        lua.create_function(|lua, token: Value| {
            let Some(token) = crate::script::binding_abi::optional_string(lua, &token) else {
                return Ok(None);
            };
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(crate::script::unit::guid_of(lua, &model, &token)?.map(auras::guid_string))
        })?,
    )?;

    g.set(
        "__classicapi_quiet_globals",
        lua.create_function(|lua, ()| {
            lua.quiet_handler_globals();
            Ok(())
        })?,
    )?;

    for (name, src) in CHUNKS {
        // One file that fails to load is reported and the rest still run.
        match lua.load(*src).set_name(format!("@ClassicAPI\\{name}")).call::<Value>(()) {
            // A chunk that answers an installer (grom's animation.lua) is run over every
            // widget kind's method table.
            Ok(Value::Function(installer)) if *name == "ref_animation.lua" => {
                let tables: mlua::Table = lua
                    .load(
                        r#"local out, seen = {}, {}
                        local host = CreateFrame("Frame"); host:Hide()
                        local function add(o) local m = o and getmetatable(o) and getmetatable(o).__index
                            if type(m) == "table" and not seen[m] then seen[m] = true; table.insert(out, m) end end
                        for _, k in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame",
                            "Slider", "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model",
                            "PlayerModel", "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap" }) do
                            local ok, f = pcall(CreateFrame, k); if ok then add(f); if f.Hide then f:Hide() end end
                        end
                        add(host:CreateTexture()); add(host:CreateFontString())
                        return out"#,
                    )
                    .set_name("@ClassicAPI\\anim-tables")
                    .call(())?;
                for t in tables.sequence_values::<mlua::Table>().flatten() {
                    if let Err(e) = installer.call::<()>(t) {
                        eprintln!("classicapi: {name} installer: {e}");
                    }
                }
            }
            // grom's region, flag and kind installers take `W`, the method tables by class name; here
            // `W.Frame` writes to every frame kind's table, and only what a table lacks.
            Ok(Value::Function(installer))
                if *name == "ref_widgets_region.lua"
                    || *name == "ref_widgets_flags.lua"
                    || *name == "ref_widgets_kinds.lua" =>
            {
                let w: mlua::Table = lua
                    .load(
                        r#"local function methods(o) local mt = o and getmetatable(o)
                            local m = mt and mt.__index; if type(m) == "table" then return m end end
                        local function writer(list)
                            return setmetatable({}, {
                                __index = function(_, k) return list[1] and list[1][k] end,
                                __newindex = function(_, k, v)
                                    for _, m in ipairs(list) do if m[k] == nil then rawset(m, k, v) end end
                                end })
                        end
                        local host = CreateFrame("Frame"); host:Hide()
                        local by, frames, seen = {}, {}, {}
                        for _, k in ipairs({ "Frame", "Button", "CheckButton", "EditBox", "ScrollFrame",
                            "Slider", "StatusBar", "MessageFrame", "ScrollingMessageFrame", "Model",
                            "PlayerModel", "GameTooltip", "ColorSelect", "SimpleHTML", "Minimap" }) do
                            local ok, f = pcall(CreateFrame, k)
                            local m = ok and methods(f)
                            if m then by[k] = m; if not seen[m] then seen[m] = true; table.insert(frames, m) end end
                            if ok and f.Hide then f:Hide() end
                        end
                        local W = { Frame = writer(frames) }
                        for k, m in pairs(by) do if k ~= "Frame" then W[k] = writer({ m }) end end
                        W.LootButton = W.Button
                        W.DressUpModel = W.PlayerModel or W.Model
                        W.TabardModel = W.PlayerModel or W.Model
                        W.PlayerModel = W.PlayerModel or W.Model
                        W.Texture = writer({ methods(host:CreateTexture()) })
                        W.FontString = writer({ methods(host:CreateFontString()) })
                        W.Font = writer({ methods(GameFontNormal or CreateFont("ClassicAPIFont")) })
                        -- One of a widget's scripts, run the way the engine runs it.
                        W.fire = function(self, script, ...)
                            local h = self.GetScript and self:GetScript(script)
                            if not h then return end
                            local old = this; this = self
                            local ok, e = pcall(h, self, unpack(arg))
                            this = old
                            if not ok then geterrorhandler()(e) end
                        end
                        return W"#,
                    )
                    .set_name("@ClassicAPI\\widget-tables")
                    .call(())?;
                if let Err(e) = installer.call::<()>(w) {
                    eprintln!("classicapi: {name} installer: {e}");
                }
            }
            // grom's Cooldown type: its installer fills `W.types.cooldown`, which namespaces.lua's
            // CreateFrame("Cooldown") builds on (__classicapi_widget_types).
            Ok(Value::Function(installer)) if *name == "ref_widgets_cooldown.lua" => {
                let w: mlua::Table = lua
                    .load(
                        r#"local f = CreateFrame("Frame"); f:Hide()
                        local mt = getmetatable(f); local m = mt and mt.__index
                        __classicapi_widget_types = __classicapi_widget_types or {}
                        return { Frame = m, types = __classicapi_widget_types,
                            fire = function(self, script, ...)
                                local h = self.GetScript and self:GetScript(script)
                                if not h then return end
                                local old = this; this = self
                                local ok, e = pcall(h, self, unpack(arg))
                                this = old
                                if not ok then geterrorhandler()(e) end
                            end }"#,
                    )
                    .set_name("@ClassicAPI\\cooldown-tables")
                    .call(())?;
                if let Err(e) = installer.call::<()>(w) {
                    eprintln!("classicapi: {name} installer: {e}");
                }
            }
            Ok(_) => {}
            Err(e) => eprintln!("classicapi: {name} failed to load: {e}"),
        }
    }
    // The later clients' XML templates come from ClassicAPI's own !!!ClassicAPI addon
    // (embed/AddOns, registered by app/mod.rs), which loads before the player's addons.
    Ok(())
}
