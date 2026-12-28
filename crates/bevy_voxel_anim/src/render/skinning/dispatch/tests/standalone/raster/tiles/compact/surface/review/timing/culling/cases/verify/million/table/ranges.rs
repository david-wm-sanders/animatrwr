//! Each job maps one complete workgroup to one visible row. The draw
//! table carries all actor-specific state, including absolute offsets.
use super::*;

use crate::render::test_support::scale::projection::{Jobs, range_bytes};

pub(super) struct Ranges {
    pub(super) buffer: Buffer,
    jobs: Jobs,
}

impl Ranges {
    pub(super) fn new(gpu: &RenderResources, groups: u32) -> Self {
        Self {
            buffer: writable(gpu, range_bytes(groups)),
            jobs: Jobs::default(),
        }
    }

    pub(super) fn prepare(&mut self, gpu: &RenderResources, rows: &[Draw]) -> u32 {
        let widths = rows.iter().map(|row| row.count.div_ceil(THREADS));
        if self.jobs.update(widths) && !rows.is_empty() {
            gpu.1
                .write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.jobs.entries));
        }
        count(self.jobs.entries.len())
    }
}
