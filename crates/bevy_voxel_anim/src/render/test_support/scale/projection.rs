//! Projection dispatch limits and packed range reuse, independent of GPU buffers.
use crate::render::test_support::{
    raster::{Draw, Instance},
    tiling::compact::THREADS,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dispatch {
    Individual,
    Padded,
    Ranges,
}

pub fn range_bytes(groups: u32) -> u64 {
    u64::from(groups) * size_of::<[u32; 2]>() as u64
}

// The padded rectangle launches idle lanes up to the widest actor. A
// flattened dispatch uses one eight-byte job per workgroup instead.
pub fn dimensions(
    draws: &[Instance],
    limits: &wgpu::Limits,
    dispatch: Dispatch,
) -> Option<(u32, u64)> {
    let z = u32::try_from(draws.len()).ok()?;
    let bytes = u64::from(z) * size_of::<Draw>() as u64;
    let max = limits.max_compute_workgroups_per_dimension;
    let mut x = 0u32;
    for d in draws {
        let groups = u32::try_from(d.points.len()).ok()?.div_ceil(THREADS);
        if groups == 0 {
            return None;
        }
        x = if dispatch == Dispatch::Ranges {
            x.checked_add(groups)?
        } else {
            x.max(groups)
        };
    }
    let extra = if dispatch == Dispatch::Ranges {
        range_bytes(x)
    } else {
        0
    };
    // Keep the original page allowance for uniforms and bookkeeping.
    if x == 0
        || x.max(z).max(2) > max
        || bytes + extra
            > limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
                .min(512 * 1024)
    {
        return None;
    }
    Some((x, bytes))
}

#[derive(Default)]
pub struct Jobs {
    widths: Vec<u32>,
    pub entries: Vec<[u32; 2]>,
}

impl Jobs {
    // Swapping models or poses with the same rounded widths leaves the
    // mapping valid. A shorter selection must also truncate the job list.
    pub fn update(&mut self, widths: impl Iterator<Item = u32> + Clone) -> bool {
        if widths.clone().eq(self.widths.iter().copied()) {
            return false;
        }
        self.widths.clear();
        self.entries.clear();
        for (row, width) in widths.enumerate() {
            self.widths.push(width);
            self.entries
                .extend((0..width).map(|group| [u32::try_from(row).unwrap(), group * THREADS]));
        }
        true
    }
}
