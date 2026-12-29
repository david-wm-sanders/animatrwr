//! Common warm-up and supervision for the retained tile comparisons.
use super::*;
use crate::render::test_support::supervised_with;
pub(super) const WARMUP: u32 = 12;

pub(super) fn supervised(gpu: &RenderResources) -> App {
    supervised_with(gpu, |_| {})
}
