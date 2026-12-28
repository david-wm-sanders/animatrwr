//! Historical timing, subgroup and tiling experiments share the coverage fixtures.
mod profile;
mod subgroups;
mod tiles;

use super::*;
use crate::point_buffer::pack_points;
use crate::render::test_support::{raster::*, shader::kernel_bindings};
use bevy_rwr_assets::VoxelPoint;
use std::ops::Range;
