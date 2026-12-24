//! Each job maps one complete workgroup to one visible row. The draw
//! table carries all actor-specific state, including absolute offsets.
use super::*;

#[derive(Default)]
struct Jobs {
    widths: Vec<u32>,
    entries: Vec<[u32; 2]>,
}

impl Jobs {
    // Swapping models or poses with the same rounded widths leaves the
    // mapping valid. A shorter selection must also truncate the job list.
    fn update(&mut self, widths: impl Iterator<Item = u32> + Clone) -> bool {
        if widths.clone().eq(self.widths.iter().copied()) {
            return false;
        }
        self.widths.clear();
        self.entries.clear();
        for (row, width) in widths.enumerate() {
            self.widths.push(width);
            self.entries
                .extend((0..width).map(|group| [count(row), group * THREADS]));
        }
        true
    }
}

pub(super) struct Ranges {
    pub(super) buffer: Buffer,
    jobs: Jobs,
}

impl Ranges {
    pub(super) fn bytes(groups: u32) -> u64 {
        u64::from(groups) * size_of::<[u32; 2]>() as u64
    }

    pub(super) fn new(gpu: &RenderResources, groups: u32) -> Self {
        Self {
            buffer: writable(gpu, Self::bytes(groups)),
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

#[test]
fn reuse_depends_on_packed_widths_only() {
    let mut jobs = Jobs::default();
    assert!(jobs.update([1, 2].into_iter()));
    assert_eq!(jobs.entries, [[0, 0], [1, 0], [1, THREADS]]);
    assert!(!jobs.update([1, 2].into_iter()));
    assert!(jobs.update([2, 1].into_iter()));
    assert_eq!(jobs.entries, [[0, 0], [0, THREADS], [1, 0]]);
    assert!(jobs.update([2].into_iter()));
    assert_eq!(jobs.entries.len(), 2);
    assert!(jobs.update(std::iter::empty()));
    assert_eq!(jobs.entries.len(), 0);
}
