//! Direct replay writes five aligned input slices per actor after the offset table.
//! Stack probes use the same eight-key threshold for every sample group.
pub(in crate::render) struct ReplayPlan {
    pub(in crate::render) ranges: Vec<[(u64, u64); 5]>,
    pub(in crate::render) bytes: u64,
}

impl ReplayPlan {
    pub(in crate::render) fn layout(rows: &[[u64; 5]], limits: &wgpu::Limits) -> Option<Self> {
        let alignment = u64::from(limits.min_storage_buffer_offset_alignment).max(4);
        let mut bytes = 20 * rows.len() as u64;
        let mut ranges = vec![];
        for row in rows {
            let mut slots = [(0, 0); 5];
            for (slot, &len) in slots.iter_mut().zip(row) {
                if len == 0 || len % 4 != 0 {
                    return None;
                }
                let offset = bytes.checked_next_multiple_of(alignment)?;
                bytes = offset.checked_add(len)?;
                *slot = (offset, len);
            }
            ranges.push(slots);
        }
        bytes = bytes.max(20);
        (bytes
            <= limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
            && u32::try_from(bytes / 4).is_ok())
        .then_some(Self { ranges, bytes })
    }
}

#[test]
fn replay_slices_are_aligned_bounded_and_disjoint() {
    let mut limits = wgpu::Limits::default();
    let rows = [[24, 8, 4, 12, 20]; 2];
    let plan = ReplayPlan::layout(&rows, &limits).unwrap();
    let mut tail = 40;
    for &(start, len) in plan.ranges.iter().flatten() {
        assert!(start >= tail);
        assert_eq!(
            start % u64::from(limits.min_storage_buffer_offset_alignment),
            0
        );
        tail = start + len;
    }
    assert_eq!(tail, plan.bytes);
    limits.max_buffer_size = tail - 1;
    assert!(ReplayPlan::layout(&rows, &limits).is_none());
    assert!(ReplayPlan::layout(&[[u64::MAX - 3; 5]], &limits).is_none());
}

#[test]
fn replay_table_and_last_byte_must_fit_the_binding() {
    let mut limits = wgpu::Limits::default();
    assert_eq!(ReplayPlan::layout(&[], &limits).unwrap().bytes, 20);
    for len in [0, 3] {
        assert!(ReplayPlan::layout(&[[len; 5]], &limits).is_none());
    }
    let rows = [[4; 5]];
    let size = ReplayPlan::layout(&rows, &limits).unwrap().bytes;
    limits.max_storage_buffer_binding_size = size;
    assert!(ReplayPlan::layout(&rows, &limits).is_some());
    limits.max_storage_buffer_binding_size -= 1;
    assert!(ReplayPlan::layout(&rows, &limits).is_none());
}

// The group starts at the image centre. Only its upper-left 4 x 4
// pixels are inside an 8 px pane, while a 32 px pane covers all 64.
pub(in crate::render) fn stack_depth(
    pixel: usize,
    clouds: usize,
    panes: usize,
    side: usize,
) -> usize {
    if pixel % 8 < side / 2 && pixel / 8 < side / 2 {
        clouds + panes
    } else {
        clouds
    }
}

#[test]
fn pane_coverage_controls_the_replay_threshold() {
    let replayed = |side| (0..64).filter(|&i| stack_depth(i, 2, 7, side) > 8).count();
    assert_eq!(replayed(8), 16);
    assert_eq!(replayed(32), 64);
    assert_eq!(stack_depth(4, 2, 7, 8), 2);
    assert_eq!(stack_depth(32, 2, 7, 8), 2);
}
