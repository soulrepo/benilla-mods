//! ClassicAPI's nameplate lifecycle events (`nameplate/Events.cpp`), run once a frame after the
//! plate driver has shown, kept and released this frame's plates, as upstream's world tick does.

use bevy::prelude::*;

pub(crate) fn build(app: &mut App) {
    app.add_systems(Update, plate_tick.after(crate::vplates::VPlateSet));
}

fn plate_tick(mut vm: crate::script_calls::VmWith<()>) {
    vm.run(|script| {
        let Some(script) = script else { return };
        benilla_ui::script::octo_mods::classicapi::units2::plate_tick(script.lua());
    });
}
