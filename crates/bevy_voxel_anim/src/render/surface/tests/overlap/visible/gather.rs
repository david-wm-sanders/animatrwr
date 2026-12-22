//! One shared parameter table and dispatch per compatible group on a page.
//! Rectangles already carry their original sample offsets. Never derive an
//! address or a tie priority from the order of these tables.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Gather {
    Individual,
    Batched,
}

#[derive(Default)]
pub(super) struct GatherStats {
    pub dispatches: usize,
    pub bytes: usize,
}

// Matches Params in compact/decode.wgsl. The first half is Rect in screen space.
pub(super) type Job = [[u32; 8]; 2];

struct Batch<K> {
    key: K,
    jobs: Vec<Job>,
    extent: UVec2,
}

fn batches<K: Eq>(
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

pub(super) enum Operation<'a> {
    Gather(Gather),
    Decode(&'a Buffer),
}

// Both passes resolve the original draw, even when two pages have
// identical model-local point indices or a character slot was reused.
pub(super) fn point_page(
    world: &World,
    draw: Entity,
) -> AssetId<bevy::render::storage::ShaderBuffer> {
    world.get::<BillboardBuffers>(draw).unwrap().points.id()
}

impl Frame<'_> {
    // The same original draw addresses the same model, current character
    // and posed range in gather, decode and cross-page composition.
    pub(super) fn jobs(&self) -> impl Fn(usize) -> Job + '_ {
        let route = self.world.resource::<Route>();
        let table = self.world.resource::<CharacterTable>();
        let (_, ranges) = self
            .world
            .resource::<SkinningScratch>()
            .posed_centres()
            .unwrap();
        move |i: usize| {
            let draw = route.draws[i].0;
            let (slot, row, _) = table.ready_row(draw).unwrap();
            let request = SurfaceRequest::new(draw, self.fades[i]).unwrap();
            [
                self.layout.words[i],
                parameters(row, &request, ranges[slot as usize].start),
            ]
        }
    }

    pub(super) fn dispatch_page(
        &self,
        encoder: &mut CommandEncoder,
        kernel: &ComputePipeline,
        gather_layout: &BindGroupLayout,
        operation: Operation<'_>,
        page: &[usize],
        stats: &mut GatherStats,
    ) {
        let (world, layout) = (self.world, self.layout);
        let (mode, decode) = match operation {
            Operation::Gather(mode) => (mode, None),
            Operation::Decode(output) => (Gather::Batched, Some(output)),
        };
        let device = world.resource::<RenderDevice>();
        let route = world.resource::<Route>();
        let pages = world.resource::<RenderAssets<GpuShaderBuffer>>();
        let (centres, _) = world.resource::<SkinningScratch>().posed_centres().unwrap();
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(kernel);
        let points_for = |i: usize| point_page(world, route.draws[i].0);
        let job = self.jobs();
        let mut dispatch = |key, jobs: &[Job], rect: UVec2| {
            let points = &pages.get(key).unwrap().buffer;
            let (binding, usage) = match mode {
                Gather::Individual => (4, BufferUsages::UNIFORM),
                Gather::Batched => (9, BufferUsages::STORAGE),
            };
            let params = device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("gather jobs"),
                contents: bytemuck::cast_slice(jobs),
                usage,
            });
            let compact = layout.format == WinnerFormat::DepthOwner;
            let mut entries = DynamicBindGroupEntries::new_with_indices((
                (binding, params.as_entire_binding()),
                (
                    if compact { 13 } else { 5 },
                    self.scratch.winners.as_entire_binding(),
                ),
            ));
            if let Some(output) = decode {
                // Dense jobs never index the directory. Supply a valid
                // read-only binding for the shared sparse shader signature.
                let slots = self
                    .scratch
                    .pool
                    .as_ref()
                    .map_or(&self.scratch.rects, |p| &p.slots);
                entries = entries.extend_with_indices((
                    (5, output.as_entire_binding()),
                    (11, slots.as_entire_binding()),
                ));
            } else {
                entries = entries.extend_with_indices((
                    (0, &self.scratch.atlas.owner.default_view),
                    (1, &self.scratch.atlas.depth.default_view),
                ));
            }
            if !compact || decode.is_some() {
                entries = entries.extend_with_indices((
                    (2, points.as_entire_binding()),
                    (3, centres.as_entire_binding()),
                ));
            }
            let groups = if let Some(pool) = &self.scratch.pool
                && decode.is_none()
            {
                assert!(matches!(mode, Gather::Batched));
                entries = entries.extend_with_indices(((11, pool.slots.as_entire_binding()),));
                let extent = jobs
                    .iter()
                    .map(|job| sparse::extent(job[0], pool.side))
                    .fold(UVec2::ZERO, UVec2::max);
                extent.extend(u32::try_from(jobs.len()).unwrap())
            } else {
                UVec3::new(
                    rect.x.div_ceil(8),
                    rect.y.div_ceil(8),
                    4 * u32::try_from(jobs.len()).unwrap(),
                )
            };
            let group = device.create_bind_group("gather winners", gather_layout, &entries);
            pass.set_bind_group(0, &*group, &[]);
            pass.dispatch_workgroups(groups.x, groups.y, groups.z);
            stats.dispatches += 1;
            stats.bytes += size_of_val(jobs);
        };
        match mode {
            Gather::Individual => {
                for &i in page {
                    dispatch(points_for(i), &[job(i)], layout.regions[i].screen.size());
                }
            }
            Gather::Batched => {
                for batch in batches(page, points_for, job, &device.limits()) {
                    dispatch(batch.key, &batch.jobs, batch.extent);
                }
            }
        }
    }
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
