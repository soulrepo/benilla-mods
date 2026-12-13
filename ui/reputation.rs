//! ClassicAPI's reputation by faction ID (`faction/Info.cpp`): `GetFactionIDByIndex`,
//! `GetFactionInfoByID`, `GetFactionParentID` and the `C_Reputation` members that read or change a
//! faction by its `Faction.dbc` ID or return the modern `FactionData` table. A faction is read as
//! the reputation pane's getters read it; one the player has no row for reads Neutral at its
//! standing, as `Faction.dbc` and the standings give it.

use mlua::{Lua, MultiValue, Table, Value};

use super::player::faction_record;
use crate::script::binding_abi::{self, number_arg};
use crate::script::reputation::octo;
use crate::script::reputation::{FactionQuery, ReputationCall};
use crate::script::Model;

/// The rank edges (`0x80928c`): rank `r` spans `[r]..[r + 1]`.
const RANK_BOUNDS: [i32; 9] = [-42000, -6000, -3000, 0, 3000, 9000, 21000, 42000, 43000];

/// Everything `ReadFactionData` fills.
#[derive(Clone, Debug, Default, PartialEq)]
struct FactionData {
    id: i64,
    rep_index: i32,
    name: String,
    description: String,
    reaction: i64,
    low: i64,
    high: i64,
    standing: i64,
    at_war: bool,
    can_toggle: bool,
    header: bool,
    collapsed: bool,
    watched: bool,
}

/// The rank (0..=7) of a standing.
fn rank_of(standing: i32) -> usize {
    (0..8).rev().find(|&r| standing >= RANK_BOUNDS[r]).unwrap_or(0)
}

/// `ReadFactionData`: `None` for an ID at or below 0 or with no `Faction.dbc` row.
fn read(lua: &Lua, model: &Model, id: i64) -> Option<FactionData> {
    let fid = u32::try_from(id).ok().filter(|&f| f > 0)?;
    let record = faction_record(fid)?;
    let got = octo::read(lua, model, FactionQuery::Of(fid));
    let (header, collapsed) = octo::header(model, id);
    let mut d = FactionData {
        id,
        rep_index: record.rep_index,
        name: record.name,
        description: record.description,
        header,
        collapsed,
        ..FactionData::default()
    };
    match got.entry {
        Some(e) => {
            d.reaction = i64::from(e.standing_id);
            d.low = i64::from(e.bar_min);
            d.high = i64::from(e.bar_max);
            d.standing = i64::from(e.standing);
            d.at_war = e.at_war;
            d.can_toggle = e.can_toggle_at_war;
            d.watched = got.watched == Some(e.rep_list_id);
        }
        None => {
            let standing = model.faction_standings.get(&fid).copied().unwrap_or(0);
            let r = rank_of(standing);
            d.reaction = r as i64 + 1;
            d.low = i64::from(RANK_BOUNDS[r]);
            d.high = i64::from(RANK_BOUNDS[r + 1]);
            d.standing = i64::from(standing);
        }
    }
    Some(d)
}

/// `PushFactionDataTable`.
fn table(lua: &Lua, d: &FactionData) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("factionID", d.id)?;
    t.set("name", d.name.as_str())?;
    t.set("description", d.description.as_str())?;
    t.set("reaction", d.reaction)?;
    t.set("currentReactionThreshold", d.low)?;
    t.set("nextReactionThreshold", d.high)?;
    t.set("currentStanding", d.standing)?;
    t.set("atWarWith", d.at_war)?;
    t.set("canToggleAtWar", d.can_toggle)?;
    t.set("isHeader", d.header)?;
    t.set("isHeaderWithRep", false)?;
    t.set("isCollapsed", d.collapsed)?;
    t.set("isWatched", d.watched)?;
    t.set("canSetInactive", !d.header && d.rep_index >= 0)?;
    t.set("isChild", false)?;
    t.set("hasBonusRepGain", false)?;
    t.set("isAccountWide", false)?;
    Ok(t)
}

/// The faction at a 1-based index among the displayed rows, `None` outside them.
fn at_index(model: &Model, index: i32) -> Option<i64> {
    let i = usize::try_from(index).ok().filter(|&i| i >= 1 && i <= model.reputation_visible)?;
    Some(octo::faction_at(model, i))
}

/// The slot of a faction with a `Faction.dbc` row and an index below 64.
fn slot_for(id: i64) -> Option<u32> {
    let record = faction_record(u32::try_from(id).ok().filter(|&f| f > 0)?)?;
    u32::try_from(record.rep_index).ok().filter(|&s| s < 64)
}

/// Whether a slot's faction is active: it has a row that is not inactive.
fn active(lua: &Lua, model: &Model, id: i64) -> bool {
    let Some(fid) = u32::try_from(id).ok().filter(|&f| f > 0) else { return false };
    slot_for(id).is_some() && !octo::read(lua, model, FactionQuery::Of(fid)).entry.is_some_and(|e| e.inactive)
}

fn ns(lua: &Lua, name: &str) -> mlua::Result<Table> {
    let g = lua.globals();
    match g.get::<Value>(name)? {
        Value::Table(t) => Ok(t),
        _ => {
            let t = lua.create_table()?;
            g.set(name, t.clone())?;
            Ok(t)
        }
    }
}

fn model(lua: &Lua) -> mlua::AppDataRef<'_, Model> {
    lua.app_data_ref::<Model>().expect("model app_data")
}

pub fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // GetFactionIDByIndex(factionIndex) -> the ID, 0 for the Other and Inactive headers; nil
    // outside the displayed rows.
    g.set(
        "GetFactionIDByIndex",
        lua.create_function(|lua, v: Value| {
            let i = number_arg(lua, v, "Usage: GetFactionIDByIndex(factionIndex)")?;
            Ok(at_index(&model(lua), i).map(|f| f.max(0)))
        })?,
    )?;
    // GetFactionInfoByID(factionID) -> GetFactionInfo's eleven, nil for no such faction.
    g.set(
        "GetFactionInfoByID",
        lua.create_function(|lua, v: Value| {
            let id = number_arg(lua, v, "Usage: GetFactionInfoByID(factionID)")?;
            let Some(d) = read(lua, &model(lua), i64::from(id)).filter(|d| !d.name.is_empty()) else {
                return Ok(MultiValue::new());
            };
            Ok(MultiValue::from_vec(vec![
                Value::String(lua.create_string(&d.name)?),
                Value::String(lua.create_string(&d.description)?),
                Value::Integer(d.reaction),
                Value::Integer(d.low),
                Value::Integer(d.high),
                Value::Integer(d.standing),
                binding_abi::flag(d.at_war),
                binding_abi::flag(d.can_toggle),
                binding_abi::flag(d.header),
                binding_abi::flag(d.collapsed),
                binding_abi::flag(d.watched),
            ]))
        })?,
    )?;
    // GetFactionParentID(factionID) -> the parent, 0 for none; nil for no such faction.
    g.set(
        "GetFactionParentID",
        lua.create_function(|lua, v: Value| {
            let id = number_arg(lua, v, "Usage: GetFactionParentID(factionID)")?;
            Ok(u32::try_from(id).ok().and_then(faction_record).map(|f| f.parent))
        })?,
    )?;

    let r = ns(lua, "C_Reputation")?;
    r.set(
        "GetFactionStandings",
        lua.create_function(|lua, ()| {
            let t = lua.create_table()?;
            for (&id, &standing) in &model(lua).faction_standings {
                t.set(id, standing)?;
            }
            Ok(t)
        })?,
    )?;
    r.set(
        "GetWatchedFactionData",
        lua.create_function(|lua, ()| {
            let m = model(lua);
            let Some(e) = octo::read(lua, &m, FactionQuery::Watched).entry else { return Ok(None) };
            let Some(mut d) = read(lua, &m, i64::from(e.faction_id)) else { return Ok(None) };
            d.watched = true;
            table(lua, &d).map(Some)
        })?,
    )?;
    r.set(
        "GetFactionDataByID",
        lua.create_function(|lua, v: Value| {
            let id = number_arg(lua, v, "Usage: C_Reputation.GetFactionDataByID(factionID)")?;
            match read(lua, &model(lua), i64::from(id)) {
                Some(d) => table(lua, &d).map(Some),
                None => Ok(None),
            }
        })?,
    )?;
    r.set(
        "GetFactionDataByIndex",
        lua.create_function(|lua, v: Value| {
            let i = number_arg(lua, v, "Usage: C_Reputation.GetFactionDataByIndex(factionSortIndex)")?;
            let m = model(lua);
            match at_index(&m, i).and_then(|f| read(lua, &m, f)) {
                Some(d) => table(lua, &d).map(Some),
                None => Ok(None),
            }
        })?,
    )?;
    // ToggleFactionAtWarByID(factionID): war for a faction at peace, peace for one at war, by the
    // same rules FactionToggleAtWar keeps (no peace below Hostile, a slot below 64).
    r.set(
        "ToggleFactionAtWarByID",
        lua.create_function(|lua, v: Value| {
            let id = number_arg(lua, v, "Usage: C_Reputation.ToggleFactionAtWarByID(factionID)")?;
            let call = {
                let m = model(lua);
                u32::try_from(id).ok().filter(|&f| f > 0).and_then(|fid| {
                    let e = octo::read(lua, &m, FactionQuery::Of(fid)).entry?;
                    let at_war = !e.at_war;
                    (e.rep_list_id < 64 && (at_war || e.standing >= -3000))
                        .then_some(ReputationCall::AtWar { rep_list_id: e.rep_list_id, at_war })
                })
            };
            match call {
                Some(c) => octo::call(lua, c),
                None => Ok(()),
            }
        })?,
    )?;
    r.set(
        "IsFactionActive",
        lua.create_function(|lua, v: Value| {
            let i = number_arg(lua, v, "Usage: C_Reputation.IsFactionActive(factionSortIndex)")?;
            let m = model(lua);
            Ok(at_index(&m, i).is_some_and(|f| active(lua, &m, f)))
        })?,
    )?;
    r.set(
        "IsFactionActiveByID",
        lua.create_function(|lua, v: Value| {
            let id = number_arg(lua, v, "Usage: C_Reputation.IsFactionActiveByID(factionID)")?;
            Ok(active(lua, &model(lua), i64::from(id)))
        })?,
    )?;
    for (name, usage, inactive) in [
        ("SetFactionInactiveByID", "Usage: C_Reputation.SetFactionInactiveByID(factionID)", true),
        ("SetFactionActiveByID", "Usage: C_Reputation.SetFactionActiveByID(factionID)", false),
    ] {
        r.set(
            name,
            lua.create_function(move |lua, v: Value| {
                let id = number_arg(lua, v, usage)?;
                match slot_for(i64::from(id)) {
                    Some(rep_list_id) => octo::call(lua, ReputationCall::Inactive { rep_list_id, inactive }),
                    None => Ok(()),
                }
            })?,
        )?;
    }
    // SetSelectedFactionByID(factionID): the selection, 0 clearing it; a negative ID does nothing.
    r.set(
        "SetSelectedFactionByID",
        lua.create_function(|lua, v: Value| {
            let id = number_arg(lua, v, "Usage: C_Reputation.SetSelectedFactionByID(factionID)")?;
            if id >= 0 {
                lua.app_data_mut::<Model>().expect("model app_data").reputation_selected = i64::from(id);
            }
            Ok(())
        })?,
    )?;
    // SetWatchedFactionByID(factionID): watch the faction's slot, -1 (none) for 0 or one without.
    r.set(
        "SetWatchedFactionByID",
        lua.create_function(|lua, v: Value| {
            let id = number_arg(lua, v, "Usage: C_Reputation.SetWatchedFactionByID(factionID)")?;
            if id < 0 {
                return Ok(());
            }
            let slot = u32::try_from(id)
                .ok()
                .filter(|&f| f > 0)
                .and_then(|fid| octo::read(lua, &model(lua), FactionQuery::Of(fid)).entry)
                .map_or(-1, |e| e.rep_list_id as i32);
            octo::call(lua, ReputationCall::Watch(slot))
        })?,
    )?;
    // The stock index verbs, mirrored into the namespace.
    for name in ["IsFactionInactive", "SetFactionInactive", "SetFactionActive", "SetSelectedFaction"] {
        r.set(name, g.get::<Value>(name)?)?;
    }
    r.set("ToggleFactionAtWar", g.get::<Value>("FactionToggleAtWar")?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::script::reputation::{FactionEntry, ReputationState};
    use crate::script::UiScript;

    fn entry(faction_id: u32, rep_list_id: u32, parent_id: u32, name: &str, header: bool) -> FactionEntry {
        FactionEntry {
            faction_id,
            rep_list_id,
            parent_id,
            name: name.into(),
            description: String::new(),
            standing: 3500,
            standing_id: 5,
            bar_min: 3000,
            bar_max: 9000,
            visible: !header,
            is_header: header,
            at_war: false,
            can_toggle_at_war: true,
            inactive: false,
        }
    }

    #[test]
    fn a_faction_reads_by_its_id_and_by_its_place_in_the_list() {
        let mut map = std::collections::HashMap::new();
        for (id, slot, parent, name) in [(72, 19, 469, "Stormwind"), (469, 11, 0, "Alliance"), (529, 13, 0, "Argent Dawn")] {
            map.insert(id, super::super::player::FactionRecord {
                name: name.into(),
                description: "d".into(),
                parent,
                rep_index: slot,
            });
        }
        super::super::player::set_factions(map);
        let mut s = UiScript::new().unwrap();
        s.set_reputation(ReputationState {
            entries: vec![entry(72, 19, 469, "Stormwind", false), entry(469, 11, 0, "Alliance", true)],
            watched: Some(19),
        });
        s.run(
            "assert(GetFactionIDByIndex(1) == 469 and GetFactionIDByIndex(2) == 72, tostring(GetFactionIDByIndex(1))) \
             assert(GetFactionIDByIndex(0) == nil and GetFactionIDByIndex(99) == nil) \
             local d = C_Reputation.GetFactionDataByID(72) \
             assert(d.name == 'Stormwind' and d.reaction == 5 and d.currentStanding == 3500 and d.isWatched) \
             assert(d.canSetInactive and not d.isHeader and d.factionID == 72) \
             local h = C_Reputation.GetFactionDataByIndex(1) \
             assert(h.isHeader and not h.canSetInactive and h.name == 'Alliance') \
             assert(C_Reputation.GetWatchedFactionData().factionID == 72) \
             local u = C_Reputation.GetFactionDataByID(529) \
             assert(u.reaction == 4 and u.currentReactionThreshold == 0 and u.nextReactionThreshold == 3000) \
             assert(C_Reputation.GetFactionDataByID(1) == nil and C_Reputation.GetFactionDataByID(0) == nil) \
             assert(GetFactionParentID(72) == 469 and GetFactionParentID(1) == nil) \
             assert(select(6, GetFactionInfoByID(72)) == 3500) \
             assert(C_Reputation.IsFactionActiveByID(72) == true and C_Reputation.IsFactionActive(2) == true) \
             assert(C_Reputation.IsFactionActiveByID(1) == false) \
             C_Reputation.SetSelectedFactionByID(72) assert(GetSelectedFaction() == 2) \
             assert(not pcall(C_Reputation.GetFactionDataByID, 'x'))",
        )
        .unwrap();
    }

    #[test]
    fn a_standing_falls_in_the_rank_whose_floor_it_reaches() {
        assert_eq!(rank_of(-42000), 0);
        assert_eq!(rank_of(-3001), 1);
        assert_eq!(rank_of(0), 3);
        assert_eq!(rank_of(2999), 3);
        assert_eq!(rank_of(42000), 7);
        assert_eq!(rank_of(-50000), 0);
    }
}
