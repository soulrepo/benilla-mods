//! ClassicAPI's loot history (`src/loot/History.cpp`), app half: the four group-loot roll packets,
//! after the engine's handlers, raised as `CLASSICAPI_LOOT_RAW(kind, ...)` for the Lua half
//! (`ui/lua/loothistory.lua`), which keeps the store and fires the `LOOT_HISTORY_*` events.
//!
//! - `START, source, slot, itemID, suffix, seed, bop` (bop nil while the item is not cached)
//! - `ROLL, source, slot, roller, rollNumber, rollType`
//! - `WON, source, slot, winner`
//! - `PASSED, source, slot`

use bevy::prelude::*;
use benilla_ui::script::ScriptValue as V;

use crate::net::handlers::NetHandlerApp as _;

pub(super) fn build(app: &mut App) {
    use benilla_protocol::SessionEventKind as K;
    app.net_handler(K::LootStartRoll, packet)
        .net_handler(K::LootRoll, packet)
        .net_handler(K::LootRollWon, packet)
        .net_handler(K::LootAllPassed, packet);
}

fn g(v: u64) -> V {
    V::Str(format!("0x{v:016X}"))
}
fn i(v: impl Into<i64>) -> V {
    V::Int(v.into())
}

fn packet(
    In(ev): In<benilla_protocol::SessionEvent>,
    items: Option<Res<crate::items::Items>>,
    mut vm: crate::script_calls::VmWith<()>,
) {
    use benilla_protocol::SessionEvent as E;
    let args = match ev {
        E::LootStartRoll(p) => {
            let bop = items
                .as_deref()
                .and_then(|it| it.template(p.item_id, 0, crate::query_cache::Ask::Read))
                .map_or(V::Nil, |t| V::Bool(t.bonding == 1));
            vec![
                V::Str("START".into()),
                g(p.looted_target),
                i(p.item_slot),
                i(p.item_id),
                i(p.random_property_id),
                i(p.suffix_factor),
                bop,
            ]
        }
        E::LootRoll(p) => vec![
            V::Str("ROLL".into()),
            g(p.looted_target),
            i(p.item_slot),
            g(p.roller),
            i(p.roll_number),
            i(p.roll_type),
        ],
        E::LootRollWon(p) => vec![V::Str("WON".into()), g(p.looted_target), i(p.item_slot), g(p.winner)],
        E::LootAllPassed(p) => vec![V::Str("PASSED".into()), g(p.looted_target), i(p.item_slot)],
        _ => return,
    };
    vm.run(|s| {
        if let Some(s) = s {
            s.fire_event("CLASSICAPI_LOOT_RAW", args);
        }
    });
}
