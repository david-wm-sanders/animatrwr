//! Batch jobs by point buffer without changing original draw addresses.
use bevy::{prelude::*, render::render_resource::WgpuLimits};

// Matches Params in compact/decode.wgsl. The first half is Rect in screen space.
pub type Job = [[u32; 8]; 2];

pub struct Batch<K> {
    pub key: K,
    pub jobs: Vec<Job>,
    pub extent: UVec2,
}

pub fn batches<K: Eq>(
    page: &[usize],
    points_for: impl Fn(usize) -> K,
    job: impl Fn(usize) -> Job,
    limits: &WgpuLimits,
) -> Vec<Batch<K>> {
    let bytes = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let limit = (bytes / size_of::<Job>() as u64)
        .min(u64::from(limits.max_compute_workgroups_per_dimension / 4));
    let limit = usize::try_from(limit).unwrap();
    assert!(limit > 0);
    let mut groups: Vec<Batch<K>> = Vec::new();
    for &index in page {
        let key = points_for(index);
        // Usually just one pooled point buffer. Keep first-seen order even
        // when a later draw returns to a previous point buffer.
        let group = if let Some(group) = groups
            .iter_mut()
            .rev()
            .find(|g| g.key == key && g.jobs.len() < limit)
        {
            group
        } else {
            groups.push(Batch {
                key,
                jobs: Vec::new(),
                extent: UVec2::ZERO,
            });
            groups.last_mut().unwrap()
        };
        let words = job(index);
        let [x, y, right, bottom, ..] = words[0];
        group.extent = group.extent.max(UVec2::new(right - x, bottom - y));
        group.jobs.push(words);
    }
    groups
}

#[test]
fn group_by_point_buffer_and_split_at_device_limits() {
    let job = |i: usize| {
        let n = u32::try_from(i).unwrap();
        [[3, 2, 10 + n, 20 - n, 3, 2, n * 1024, 0], [n; 8]]
    };
    for limits in [
        WgpuLimits {
            max_compute_workgroups_per_dimension: 8,
            ..default()
        },
        WgpuLimits {
            max_storage_buffer_binding_size: 128,
            ..default()
        },
    ] {
        let groups = batches(&[3, 1, 4, 2, 0], |i| i == 1, job, &limits);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].jobs, [job(3), job(4)]);
        assert_eq!(groups[0].extent, UVec2::new(11, 15));
        assert_eq!(groups[1].jobs, [job(1)]);
        assert_eq!(groups[2].jobs, [job(2), job(0)]);
    }
}

// Compact ordering for 7B and 6D. Two individually bound pages avoid requiring
// descriptor indexing. Larger page sets must keep the shaded control.
pub fn fits(limits: &WgpuLimits, pages: usize, draws: usize) -> bool {
    (1..=2).contains(&pages)
        && draws > 0
        && limits.max_storage_buffers_per_shader_stage >= 8
        && limits.max_bindings_per_bind_group >= 15
        && (draws as u64)
            .checked_mul(size_of::<Job>() as u64)
            .is_some_and(|bytes| {
                bytes
                    <= limits
                        .max_buffer_size
                        .min(limits.max_storage_buffer_binding_size)
            })
}

#[test]
fn require_complete_point_page_and_job_bindings() {
    let mut limits = WgpuLimits {
        max_storage_buffers_per_shader_stage: 8,
        max_bindings_per_bind_group: 15,
        max_storage_buffer_binding_size: 128,
        ..default()
    };
    assert!(fits(&limits, 2, 2));
    assert!(!fits(&limits, 3, 2));
    assert!(!fits(&limits, 1, 3));
    limits.max_storage_buffers_per_shader_stage = 7;
    assert!(!fits(&limits, 1, 1));
    limits.max_storage_buffers_per_shader_stage = 8;
    limits.max_bindings_per_bind_group = 14;
    assert!(!fits(&limits, 1, 1));
}
