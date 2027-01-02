//! Split only the input stages. Table indices and candidate ranks are assigned
//! in stable owner order before the first page lookup.
use super::{
    Inputs, Issue, LayoutId, PipelineKey, Views,
    layout::{self, CHUNK, Layout, Pages, Reservation},
    pipelines::{Pipelines, Ready, Slot},
};
use bevy::{
    prelude::*,
    render::render_resource::{BindingResource, Buffer, WgpuLimits},
};
use std::ops::Range;

#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    pub id: LayoutId,
    pub pages: Pages<&'a Buffer>,
}

impl Source<'_> {
    fn key(self) -> (LayoutId, Pages<bevy::render::render_resource::BufferId>) {
        (self.id, self.pages.map(Buffer::id))
    }
}

// Each group has exact-length storage bindings. The shaders use arrayLength
// to discard padding workgroups in two-dimensional dispatches.
pub(super) struct Group {
    source: LayoutId,
    pages: Pages<Buffer>,
    jobs: Range<u32>,
    ranges: Range<u32>,
}

impl Group {
    pub fn input(&self, base: Reservation) -> Reservation {
        Reservation {
            inputs: self.pages.clone().map(|b| (b.id(), b.size())),
            private: 0,
            ..base
        }
    }

    pub fn binding<'a>(
        &'a self,
        slot: Slot,
        buffers: &'a bevy::platform::collections::HashMap<Slot, Buffer>,
    ) -> BindingResource<'a> {
        let (span, stride) = match slot {
            Slot::Points => return self.pages.points.as_entire_binding(),
            Slot::Poses => {
                let Some(poses) = &self.pages.poses else {
                    unreachable!("static projection never binds poses")
                };
                return poses.as_entire_binding();
            }
            Slot::Jobs => (&self.jobs, 16),
            Slot::Ranges => (&self.ranges, 8),
            _ => return buffers[&slot].as_entire_binding(),
        };
        let BindingResource::Buffer(mut b) = buffers[&slot].as_entire_binding() else {
            unreachable!()
        };
        b.offset = u64::from(span.start) * stride;
        b.size = std::num::NonZeroU64::new(u64::from(span.end - span.start) * stride);
        BindingResource::Buffer(b)
    }
}

#[derive(Default)]
pub(super) struct Groups {
    list: Vec<Group>,
    // Producer stages begin immediately after the scene snapshot.
    producer_indices: Vec<usize>,
    // Per-owner offsets in units of jobs and projection ranges.
    pub offsets: Vec<(Option<usize>, usize)>,
}

impl Groups {
    pub fn producer(&self, stage: usize) -> Option<&Group> {
        let i = *self.producer_indices.get(stage.checked_sub(1)?)?;
        Some(&self.list[i])
    }

    pub fn extra_inputs(&self) -> impl Iterator<Item = &Group> {
        self.list.iter().skip(1)
    }

    pub fn plan(
        sources: &[Source],
        counts: &[u32],
        layout: &mut Layout,
        limits: &WgpuLimits,
    ) -> Result<Self, Issue> {
        let first = sources[0].key();
        if sources.iter().all(|s| s.key() == first) {
            if first.1.poses.is_none() {
                layout.jobs = 0;
                layout.skin_groups = UVec3::ZERO;
            }
            return Ok(Self::default());
        }
        let mut plan = Self::default();
        let mut index = bevy::platform::collections::HashMap::new();
        for (&source, &count) in sources.iter().zip(counts) {
            let i = *index.entry(source.key()).or_insert_with(|| {
                plan.list.push(Group {
                    source: source.id,
                    pages: source.pages.map(Clone::clone),
                    jobs: 0..0,
                    ranges: 0..0,
                });
                plan.list.len() - 1
            });
            let g = &mut plan.list[i];
            if source.pages.poses.is_some() {
                g.jobs.end += count.div_ceil(CHUNK);
            }
            g.ranges.end += count.div_ceil(128);
        }
        let align = limits.min_storage_buffer_offset_alignment.max(16);
        let (mut jobs, mut ranges) = (0u32, 0u32);
        for g in &mut plan.list {
            if g.jobs.end > 0 {
                jobs = jobs
                    .checked_next_multiple_of(align / 16)
                    .ok_or(Issue::Extent)?;
                g.jobs.start = jobs;
                jobs = jobs.checked_add(g.jobs.end).ok_or(Issue::Extent)?;
                g.jobs.end = jobs;
            }
            ranges = ranges
                .checked_next_multiple_of(align / 8)
                .ok_or(Issue::Extent)?;
            g.ranges.start = ranges;
            ranges = ranges.checked_add(g.ranges.end).ok_or(Issue::Extent)?;
            g.ranges.end = ranges;
        }
        layout.jobs = jobs;
        layout.ranges = ranges;
        let mut cursors: Vec<_> = plan
            .list
            .iter()
            .map(|g| (g.jobs.start, g.ranges.start))
            .collect();
        for (&source, &count) in sources.iter().zip(counts) {
            let (j, r) = &mut cursors[index[&source.key()]];
            plan.offsets
                .push((source.pages.poses.map(|_| *j as usize), *r as usize));
            *j += count.div_ceil(CHUNK);
            *r += count.div_ceil(128);
        }
        Ok(plan)
    }

    pub fn reserve_inputs(
        &self,
        estimate: impl FnOnce() -> Result<Reservation, Issue>,
        limits: &WgpuLimits,
        held: &mut Vec<Reservation>,
    ) -> Result<(), Issue> {
        if !self.list.is_empty() {
            let base = estimate()?;
            for g in self.extra_inputs() {
                let input = g.input(base);
                input.validate_inputs(limits)?;
                held.push(input);
            }
        }
        Ok(())
    }

    pub fn producers(
        &mut self,
        ready: &mut Ready,
        layout: &Layout,
        #[cfg(test)] reverse: bool,
        mut load: impl FnMut(LayoutId, &Layout) -> Result<Ready, Issue>,
    ) -> Result<(), Issue> {
        if self.list.is_empty() {
            return Ok(());
        }
        let end = producer_end(ready)?;
        let mut stages = Vec::new();
        for i in 0..self.list.len() {
            #[cfg(test)]
            let i = if reverse { self.list.len() - 1 - i } else { i };
            let g = &self.list[i];
            let mut part = *layout;
            part.projection_groups =
                layout::linear_dispatch(g.ranges.end - g.ranges.start, layout.group_limit)?;
            if !g.jobs.is_empty() {
                part.skin_groups =
                    layout::linear_dispatch(g.jobs.end - g.jobs.start, layout.group_limit)?;
            }
            let mut shader = load(g.source, &part)?;
            let stop = producer_end(&shader)?;
            self.producer_indices
                .extend(std::iter::repeat_n(i, stop - 1));
            stages.extend(shader.stages.drain(1..stop));
        }
        ready.stages.splice(1..end, stages);
        Ok(())
    }
}

// Snapshot precedes all input stages. Projection is the final writer of Sources.
fn producer_end(ready: &Ready) -> Result<usize, Issue> {
    ready
        .stages
        .iter()
        .position(|(_, entries, _)| entries.iter().any(|e| e.1 == Slot::Sources))
        .map(|i| i + 1)
        .ok_or(Issue::Pipeline)
}

impl Views {
    pub(super) fn pipeline<'a>(
        pipes: &'a mut bevy::platform::collections::HashMap<PipelineKey, Pipelines>,
        shared: &mut super::pipelines::SharedStages,
        key: PipelineKey,
        inputs: &Inputs,
    ) -> &'a Pipelines {
        pipes.entry(key).or_insert_with(|| {
            Pipelines::queue_source(
                &inputs.cache,
                &inputs.server,
                key.adaptive,
                key.effects,
                key.routing,
                inputs.registry.descriptor(key.layout),
                shared,
            )
        })
    }
}
