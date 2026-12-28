//! Historical profiling and scale trials using the shared tile fixtures.
mod compact;
mod profile;

use super::*;
use crate::render::test_support::tiling::{Kernels, RECORD, SIDE, Tiled};
use wgpu::BufferDescriptor;
