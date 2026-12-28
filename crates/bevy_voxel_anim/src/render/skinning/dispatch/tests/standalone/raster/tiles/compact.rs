//! Historical profiles, surface comparisons and scaling experiments.
mod grid;
mod profile;
mod scale;
mod surface;

use super::*;
use crate::render::test_support::tiling::compact::{
    BLOCK, COUNT, Compact, ENTRIES, Lists, OFFSETS, PROJECT, PointProjection, SCAN, SCATTER, SHADE,
    SOURCE, THREADS, TOTALS, budget, compare, dispatch, regions, words,
};
