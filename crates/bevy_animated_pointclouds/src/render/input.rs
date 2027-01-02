#[cfg(test)]
use bevy::{prelude::*, render::storage::ShaderBuffer};
pub(super) use bevy_animated_pointclouds::draw::{CloudDeformation, CloudInput};
#[cfg(test)]
pub(super) use bevy_animated_pointclouds::{BillboardBuffers, SkinnedUniforms, draw::*};

#[cfg(test)]
include!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/render/input/checks.rs"
));
