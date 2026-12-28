//! Stage 7A. Compare whole-character rejection before staged skinning
//! and projection. The control keeps every eligible draw in original order.
mod cases;
mod coarse;
use super::*;
use crate::{
    bounds::BoneBounds,
    render::{
        test_support::culling::{Character, Masks, VISIBILITY, View},
        visibility::Bounds,
    },
};
use bevy::camera::primitives::{Aabb, Sphere};
use std::time::Instant;

// Projection-only replay. Use the otherwise empty binning clock channel.
const MASK: usize = BIN;

#[derive(Clone, Copy, PartialEq)]
enum Selection {
    Coarse,
    All,
    Cpu,
    Gpu,
}

struct Pipelines {
    renderer: Rasteriser,
    visibility: ComputePipeline,
    masked_skin: ComputePipeline,
    project: [ComputePipeline; 2],
}

impl Pipelines {
    fn new(renderer: Rasteriser) -> Self {
        let gpu = &renderer.gpu;
        Self {
            visibility: kernel(gpu, VISIBILITY, "visibility", None),
            masked_skin: kernel(gpu, SKIN_CENTRES, "skin_centres", Some("MASKED_SKINNING")),
            project: [None, Some("CULL")].map(|feature| kernel(gpu, SOURCE, "project", feature)),
            renderer,
        }
    }
}

// Reuse these allocations across turns, reveals and slot replacements.
// Centre ranges follow draw order, even for two poses of one source page.
#[derive(Clone)]
struct Scratch {
    layers: u32,
    points: Buffer,
    centres: Buffer,
    masks: Buffer,
    records: Vec<Buffer>,
    starts: Vec<u32>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap()
}

// Only the standalone CPU diagnostic instantiates the timed path. Keep
// the two per-draw intervals nested within the projection setup interval.
#[derive(Default)]
struct ProjectionCosts {
    uniforms: CreationCost,
    groups: CreationCost,
}

#[derive(Default)]
struct CreationCost {
    ns: u128,
    calls: u32,
}

impl CreationCost {
    fn measure<const TRACE: bool, T>(&mut self, create: impl FnOnce() -> T) -> T {
        if !TRACE {
            return create();
        }
        let start = Instant::now();
        let value = create();
        self.ns += start.elapsed().as_nanos();
        self.calls += 1;
        value
    }
}

enum ProjectionMode<'a> {
    Normal,
    Character,
    Clusters {
        kernel: &'a ComputePipeline,
        bindings: &'a [(u32, &'a Buffer)],
        ranges: &'a [[u32; 2]],
        rejects: bool,
    },
    Bones {
        kernel: &'a ComputePipeline,
        masks: &'a Buffer,
        ranges: Option<&'a [Buffer; 2]>,
    },
}

impl ProjectionMode<'_> {
    // The spare phase word carries the address or plane bits expected
    // by this variant. Cluster dispatches can skip an entire draw.
    fn dispatch(
        &self,
        selected: &Masks,
        view: usize,
        slot: usize,
        draws: &[Instance],
    ) -> (u32, u32) {
        let index = view * draws.len() + slot;
        let phase = match self {
            Self::Clusters { ranges, .. } => return ranges[index].into(),
            Self::Bones { .. } => count(index + draws.len()),
            _ if selected.planes.is_empty() => count((view + 1) * selected.stride * 32 + slot),
            _ => u32::from(selected.planes[index]),
        };
        let groups = match self {
            Self::Bones {
                ranges: Some(_), ..
            } => count(MAX_BONES),
            _ => count(draws[slot].points.len()).div_ceil(THREADS),
        };
        (phase, groups)
    }
}

impl Scratch {
    fn new(r: &Rasteriser, points: &[VoxelPoint], draws: &[Instance], views: usize) -> Self {
        Self::with_layers(r, points, draws, views, 2)
    }

    fn with_layers(
        r: &Rasteriser,
        points: &[VoxelPoint],
        draws: &[Instance],
        views: usize,
        layers: u32,
    ) -> Self {
        let source = r.storage(bytemuck::cast_slice(&pack_points(points)));
        Self::with_buffer(r, source, draws, views, layers)
    }

    fn with_buffer(
        r: &Rasteriser,
        points: Buffer,
        draws: &[Instance],
        views: usize,
        layers: u32,
    ) -> Self {
        assert!(matches!(layers, 1 | 2));
        let mut total = 0;
        let starts = draws
            .iter()
            .map(|d| {
                let start = total;
                total += count(d.points.len());
                start
            })
            .collect();
        let allocate = |size| {
            r.gpu.0.create_buffer(&BufferDescriptor {
                label: None,
                size,
                mapped_at_creation: false,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            })
        };
        Self {
            layers,
            points,
            centres: allocate(u64::from(total) * 16),
            masks: allocate(u64::from(count(draws.len().div_ceil(32) * (views + 1))) * 4),
            records: (0..views)
                .map(|_| allocate(u64::from(total) * u64::from(layers) * RECORD))
                .collect(),
            starts,
        }
    }

    fn visibility(
        &self,
        replay: &mut Replay,
        pipes: &Pipelines,
        views: &[View],
        actors: &[Character],
        eligible: &Masks,
    ) {
        let r = &pipes.renderer;
        let bounds: Vec<_> = actors
            .iter()
            .map(|c| Bounds::new(&c.world, c.bounds.as_ref(), None, false))
            .collect();
        let planes: Vec<_> = views
            .iter()
            .flat_map(|v| {
                v.frustum.half_spaces[..5]
                    .iter()
                    .map(bevy::shape::HalfSpace::normal_d)
            })
            .collect();
        let mut header = vec![count(actors.len()), count(eligible.stride)];
        header.extend_from_slice(&eligible.bits[eligible.stride..]);
        let inputs = [
            r.storage(bytemuck::cast_slice(&bounds)),
            r.storage(bytemuck::cast_slice(&planes)),
            r.storage(bytemuck::cast_slice(&header)),
        ];
        let pipeline = pipes.visibility.clone();
        let group = bind(
            &r.gpu,
            &pipeline,
            &[
                (0, &inputs[0]),
                (1, &inputs[1]),
                (2, &inputs[2]),
                (3, &self.masks),
            ],
        );
        let masks = self.masks.clone();
        let groups = UVec3::new(count(actors.len()).div_ceil(64), count(views.len()), 1);
        replay.bytes += inputs.iter().map(|b| b.size()).sum::<u64>() + masks.size();
        replay.calls += 1;
        replay.labels.push(MASK);
        replay.steps.push(Box::new(move |e, stamp| {
            e.clear_buffer(&masks, 0, None);
            dispatch(e, &pipeline, &group, groups);
            stamp(e);
        }));
    }

    fn skin<'a>(
        &self,
        replay: &mut Replay<'a>,
        pipes: &'a Pipelines,
        draws: &[Instance],
        selected: &Masks,
        masked: bool,
    ) {
        let r = &pipes.renderer;
        let mut jobs = Vec::new();
        let mut groups = 0;
        for (i, d) in draws.iter().enumerate() {
            if !selected.has(0, i) {
                continue;
            }
            jobs.extend([
                count(d.points.start),
                self.starts[i],
                count(d.points.len()),
                count(i),
            ]);
            if masked {
                jobs.push(count(i));
            }
            groups += 1;
        }
        if groups == 0 {
            return;
        }
        let poses: Vec<_> = draws.iter().map(|d| d.pose).collect();
        let bones = r.storage(bytemuck::cast_slice(&poses));
        let jobs = r.storage(bytemuck::cast_slice(&jobs));
        let mut bindings = vec![
            (0, &self.points),
            (1, &bones),
            (2, &jobs),
            (3, &self.centres),
        ];
        let pipeline = if masked {
            bindings.push((4, &self.masks));
            &pipes.masked_skin
        } else {
            r.skin.as_ref().unwrap()
        };
        replay.bytes += bones.size() + jobs.size();
        replay.pass(SKIN, pipeline, bind(&r.gpu, pipeline, &bindings), groups);
    }

    fn project(
        &self,
        replay: &mut Replay,
        pipes: &Pipelines,
        draws: &[Instance],
        views: &[View],
        selected: &Masks,
        mode: ProjectionMode,
    ) {
        self.prepare_projection::<false>(replay, pipes, draws, views, selected, mode);
    }

    fn projection_draw(&self, camera: &Camera, i: usize, d: &Instance, phase: u32) -> Draw {
        let transform = camera.view;
        Draw {
            clip_from_world: camera.projection.get_clip_from_view()
                * transform.to_matrix().inverse(),
            world_from_local: d.world,
            size: camera.size,
            point_start: count(d.points.start),
            centre_start_or_layers: self.starts[i],
            count: count(d.points.len()),
            flags: d.flags,
            phase,
            rank_start: self.starts[i] * self.layers,
            outline_shift: (*transform.forward() * 2.5).to_array(),
            outline_color: 0xff00_0000,
            right: transform.right().to_array(),
            widths: d.widths,
            up: transform.up().to_array(),
            samples: SAMPLES,
        }
    }

    fn prepare_projection<const TRACE: bool>(
        &self,
        replay: &mut Replay,
        pipes: &Pipelines,
        draws: &[Instance],
        views: &[View],
        selected: &Masks,
        mode: ProjectionMode,
    ) -> ProjectionCosts {
        let mut costs = ProjectionCosts::default();
        let gpu = &pipes.renderer.gpu;
        let pipeline = match mode {
            ProjectionMode::Normal => &pipes.project[0],
            ProjectionMode::Character => &pipes.project[1],
            ProjectionMode::Bones { kernel, .. } | ProjectionMode::Clusters { kernel, .. } => {
                kernel
            }
        }
        .clone();
        let mut groups = Vec::new();
        let mut clear = Vec::new();
        for (v, view) in views.iter().enumerate() {
            let camera = &view.camera;
            let records = &self.records[v];
            replay.bytes += records.size();
            // A rejected draw must leave zero footprints for the flat bin scan.
            // Skip clearing only when every rank is overwritten unconditionally.
            if !matches!(
                mode,
                ProjectionMode::Normal | ProjectionMode::Clusters { rejects: false, .. }
            ) || (0..draws.len()).any(|i| !selected.has(v + 1, i))
            {
                clear.push(records.clone());
            }
            for (i, d) in draws.iter().enumerate() {
                if !selected.has(v + 1, i) {
                    continue;
                }
                let (phase, groups_x) = mode.dispatch(selected, v, i, draws);
                if groups_x == 0 {
                    continue;
                }
                let params = self.projection_draw(camera, i, d, phase);
                let params = costs
                    .uniforms
                    .measure::<TRACE, _>(|| params.uniform(&gpu.0));
                replay.bytes += params.size();
                let mut inputs = vec![
                    (0, &params),
                    (1, &self.centres),
                    (2, &self.points),
                    (3, records),
                ];
                match mode {
                    ProjectionMode::Normal => {}
                    ProjectionMode::Clusters { bindings, .. } => {
                        inputs.extend_from_slice(bindings);
                    }
                    ProjectionMode::Character => inputs.push((15, &self.masks)),
                    ProjectionMode::Bones { masks, ranges, .. } => {
                        inputs.push((5, masks));
                        if let Some([spans, ids]) = ranges {
                            inputs.extend([(8, spans), (9, ids)]);
                        }
                    }
                }
                let group = costs
                    .groups
                    .measure::<TRACE, _>(|| bind(gpu, &pipeline, &inputs));
                groups.push((group, groups_x));
            }
        }
        queue_projection(replay, pipeline, groups, clear, 1, self.layers);
        costs
    }
}

fn queue_projection(
    replay: &mut Replay,
    pipeline: ComputePipeline,
    groups: Vec<(BindGroup, u32)>,
    clear: Vec<Buffer>,
    rows: u32,
    layers: u32,
) {
    replay.calls += count(groups.len());
    replay.labels.push(PROJECT_VIEW);
    replay.steps.push(Box::new(move |e, stamp| {
        for b in &clear {
            e.clear_buffer(b, 0, None);
        }
        let mut pass = e.begin_compute_pass(&default());
        pass.set_pipeline(&pipeline);
        for (group, n) in &groups {
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(*n, layers, rows);
        }
        drop(pass);
        stamp(e);
    }));
}

#[test]
#[ignore = "supervised release GPU replay with vanilla assets and Stage 1 draw CSVs"]
fn profile_character_culling() {
    profile(cases::run);
}

#[test]
#[ignore = "supervised release comparison of posed and clip-scoped bounds"]
fn profile_coarse_culling() {
    profile(cases::run_coarse);
}

fn profile(run: fn(&mut App, &Pipelines)) {
    profile_with_device(new_device, run);
}

fn profile_with_device(device: fn() -> RenderResources, run: fn(&mut App, &Pipelines)) {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let renderer = Rasteriser::on_device(grid::axes(), false, device());
    let mut app = supervised(&renderer.gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let pipes = Pipelines::new(renderer);
    supervision::admit_timing(&mut app, "character-culling").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    run(&mut app, &pipes);
    supervision::boundary(&mut app, "after").unwrap();
}
