//! 4D. Rebind the same dispatches to disjoint aligned slices. The
//! ordinary consumer and this trial use the same shader and schedule.
use super::*;

struct Plan {
    ranges: Vec<[(u64, u64); 5]>,
    bytes: u64,
}
impl Plan {
    fn layout(rows: &[[u64; 5]], limits: &wgpu::Limits) -> Option<Self> {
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

pub(super) struct Target {
    pub(super) replay: Buffer,
    _lease: Lease,
    alternate: Vec<(BindGroup, scale::atlas::producer::matched::Redirect, u64)>,
}
impl Target {
    pub(super) fn new(world: &World, actors: &[Actor]) -> Self {
        let gpu = &world.resource::<Host>().pipes.renderer.gpu;
        let rows: Vec<_> = actors
            .iter()
            .map(|a| a.bins.data.each_ref().map(|b| b.size()))
            .collect();
        let plan = Plan::layout(&rows, &gpu.0.limits()).unwrap();
        let lease = world
            .resource::<budget::Account>()
            .shared
            .auxiliary(plan.bytes)
            .unwrap();
        let replay = writable(gpu, plan.bytes);
        let table: Vec<_> = plan
            .ranges
            .iter()
            .map(|r| r.map(|(offset, _)| u32::try_from(offset / 4).unwrap()))
            .collect();
        if !table.is_empty() {
            gpu.1.write_buffer(&replay, 0, bytemuck::cast_slice(&table));
        }
        let alternate = actors
            .iter()
            .zip(plan.ranges)
            .map(|(actor, row)| {
                let TrialProjection::Table(table) = &actor.batch.projection else {
                    panic!("expected range projection")
                };
                let projection = table.redirect(gpu, &actor.scratch, &replay, row[0]);
                let scatter = actor.bins.redirect(gpu, &replay, &row);
                (projection, scatter, row[4].0)
            })
            .collect();
        eprintln!(
            "direct_bytes,{},{}",
            plan.bytes,
            rows.iter().flatten().sum::<u64>()
        );
        Self {
            replay,
            _lease: lease,
            alternate,
        }
    }
    pub(super) fn swap(&mut self, actors: &mut [Actor]) {
        for (actor, (projection, passes, paint)) in actors.iter_mut().zip(&mut self.alternate) {
            let TrialProjection::Table(table) = &mut actor.batch.projection else {
                unreachable!()
            };
            table.swap_target(projection);
            actor.bins.swap_target(passes);
            actor.paint_offset = if actor.paint_offset.is_some() {
                None
            } else {
                Some((self.replay.clone(), *paint))
            };
        }
    }
}

#[test]
fn replay_slices_are_aligned_bounded_and_disjoint() {
    let mut limits = wgpu::Limits::default();
    let rows = [[24, 8, 4, 12, 20]; 2];
    let plan = Plan::layout(&rows, &limits).unwrap();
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
    assert!(Plan::layout(&rows, &limits).is_none());
    assert!(Plan::layout(&[[u64::MAX - 3; 5]], &limits).is_none());
}
