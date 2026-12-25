//! `C_Spell.CastAtCursor`'s placement: the spell is cast from Lua (`ui/lua/basics3.lua`), and
//! while its ground reticle is up the next frames commit it at the world point under the cursor,
//! as a terrain click there would.

use bevy::prelude::*;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, place);
}

fn place(
    occlusion: Option<Res<crate::target::PickOcclusion>>,
    index: Option<Res<crate::net::GuidIndex>>,
    bodies: Query<&Transform>,
    mut ladder: crate::spell::CastLadder,
) {
    use benilla_ui::script::octo_mods::classicapi::last::CAST_AT_UNIT;
    use benilla_ui::script::octo_mods::classicapi::player::CAST_AT_CURSOR;
    use std::sync::atomic::Ordering::Relaxed;
    let left = CAST_AT_CURSOR.load(Relaxed);
    if left == 0 {
        return;
    }
    if !ladder.ground.active() {
        // The cast may arm a frame later; give it a few.
        CAST_AT_CURSOR.store(left - 1, Relaxed);
        if left == 1 {
            CAST_AT_UNIT.store(0, Relaxed);
        }
        return;
    }
    CAST_AT_CURSOR.store(0, Relaxed);
    // `C_Item.UseAtUnit` places it where the unit stands instead.
    let point = match CAST_AT_UNIT.swap(0, Relaxed) {
        0 => occlusion.and_then(|o| o.point),
        guid => index.and_then(|i| Some(bodies.get(*i.0.get(&guid)?).ok()?.translation)),
    };
    let Some(point) = point else { return };
    let at = benilla_assets::coords::bevy_to_wow(point);
    if let Some((spell_id, commit, bound)) = ladder.ground.location_commit(at) {
        ladder.commit_targeted(spell_id, commit, bound);
    }
}
