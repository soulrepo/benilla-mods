//! The talent preview's two reads of the engine half (`talent/Preview.cpp`): a talent's
//! `Talent.dbc` id and prerequisite ranks, which 1.12's `GetTalentInfo` does not give, and the
//! learn request at a chosen rank. The plan itself is `lua/talents.lua`.

use mlua::{Lua, MultiValue, Value};

use crate::script::Model;

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    // __classicapi_talent(tab, index) -> talentID, tier, column, rank, maxRank,
    // { {tier, column, rank needed}... }; nothing for no such talent.
    lua.globals().set(
        "__classicapi_talent",
        lua.create_function(|lua, (tab, index): (usize, usize)| {
            let view = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                crate::script::talent::talent_at(lua, &model, tab, index)
            };
            let Some(t) = view else { return Ok(MultiValue::new()) };
            let prereqs = lua.create_table()?;
            for (i, p) in t.prereqs.iter().enumerate() {
                let e = lua.create_table()?;
                e.raw_set(1, p.tier)?;
                e.raw_set(2, p.column)?;
                e.raw_set(3, p.required_rank)?;
                prereqs.raw_set(i + 1, e)?;
            }
            Ok(MultiValue::from_vec(vec![
                Value::Integer(t.talent_id.into()),
                Value::Integer(t.tier.into()),
                Value::Integer(t.column.into()),
                Value::Integer(t.rank.into()),
                Value::Integer(t.max_rank.into()),
                Value::Table(prereqs),
            ]))
        })?,
    )?;
    // __classicapi_learn_talent(talentID, rank): CMSG_LEARN_TALENT with the 1-based rank, as
    // LearnTalent builds it (the 0-based rank on the wire).
    lua.globals().set(
        "__classicapi_learn_talent",
        lua.create_function(|lua, (talent_id, rank): (u32, u32)| {
            if rank == 0 {
                return Ok(());
            }
            crate::script::calls::submit(
                lua,
                crate::script::ScriptCall::Talent(crate::script::TalentCall::Learn { talent_id, rank: rank - 1 }),
            )
        })?,
    )?;
    Ok(())
}
