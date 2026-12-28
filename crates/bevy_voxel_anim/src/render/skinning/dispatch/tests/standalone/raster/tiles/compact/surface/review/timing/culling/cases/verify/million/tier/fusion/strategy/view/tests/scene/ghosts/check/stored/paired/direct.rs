//! 4D. Rebind the same dispatches to disjoint aligned slices. The
//! ordinary consumer and this trial use the same shader and schedule.
use super::*;
use crate::render::test_support::winners::replay::ReplayPlan;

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
        let plan = ReplayPlan::layout(&rows, &gpu.0.limits()).unwrap();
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
