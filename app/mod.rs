//! benilla-octo's own changes that leave the 1.12.1 client's behaviour, each off by default. Their
//! CVars are declared in the UI half.

use bevy::prelude::*;

pub(crate) mod packets;

pub(crate) fn build(app: &mut App) {
    packets::build(app);
}
