//! 6D. Replay prepared views with resident inputs and freshly computed
//! winners. Only the timed staged path submits the extra skinning pass.
//! Frozen or paused inputs retain the centres prepared before warm-up.
mod clock;
mod culling;
mod fixtures;
mod slots;

use super::*;
use clock::measure;

const SKIN: usize = 0;
const PROJECT_VIEW: usize = 1;
const BIN: usize = 2;
const SHADE_VIEW: usize = 3;
const GATHER: usize = 4;
const RESOLVE: usize = 5;
const PHASES: usize = 6;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Staged,
    Late,
    Baked,
}

type Encoder = wgpu::CommandEncoder;
type Step<'a> = Box<dyn Fn(&mut Encoder, &mut dyn FnMut(&mut Encoder)) + 'a>;

#[derive(Default)]
struct Replay<'a> {
    steps: Vec<Step<'a>>,
    labels: Vec<usize>,
    outputs: Vec<Buffer>,
    status: Vec<Buffer>,
    // Sum of resident payloads used by this replay, excluding direct-draw
    // scaffolding and the clock. Captured inputs stay fixed for a sample.
    bytes: u64,
    calls: u32,
}

impl<'a> Replay<'a> {
    fn run(&self, e: &mut Encoder, stamp: &mut dyn FnMut(&mut Encoder)) {
        for step in &self.steps {
            step(e, stamp);
        }
    }

    fn pass(&mut self, phase: usize, pipeline: &'a ComputePipeline, group: BindGroup, groups: u32) {
        self.labels.push(phase);
        self.calls += 1;
        self.steps.push(Box::new(move |e, stamp| {
            dispatch(e, pipeline, &group, UVec3::new(groups, 1, 1));
            stamp(e);
        }));
    }

    // Use the production job layout, one workgroup per draw. The setup
    // pass in Rasteriser::prepare seeds paused poses outside the interval.
    fn skin(&mut self, renderer: &'a Rasteriser, frame: &Frame, draws: &[Instance]) {
        let Some(skin) = &renderer.skin else { return };
        let mut start = 0;
        let jobs: Vec<_> = draws
            .iter()
            .enumerate()
            .map(|(slot, d)| {
                let n = u32::try_from(d.points.len()).unwrap();
                let job = [
                    u32::try_from(d.points.start).unwrap(),
                    start,
                    n,
                    u32::try_from(slot).unwrap(),
                ];
                start += n;
                job
            })
            .collect();
        let poses: Vec<_> = draws.iter().map(|d| d.pose).collect();
        let bones = renderer.storage(bytemuck::cast_slice(&poses));
        let jobs = renderer.storage(bytemuck::cast_slice(&jobs));
        self.bytes += jobs.size() + bones.size();
        let group = bind(
            &renderer.gpu,
            skin,
            &[
                (0, &frame.batches[0].points),
                (1, &bones),
                (2, &jobs),
                (3, frame.staged_centres()),
            ],
        );
        self.pass(SKIN, skin, group, u32::try_from(draws.len()).unwrap());
    }

    fn tiles(
        &mut self,
        trial: &'a Trial,
        frame: Frame,
        fine: Lists,
        coarse: Option<regions::Regions>,
    ) {
        self.bytes += fine.records.size() + fine.status.size() + list_bytes(&fine);
        self.calls += 7;
        let last = if let Some(regions) = &coarse {
            self.bytes += list_bytes(&regions.bins);
            self.calls += 5;
            9
        } else {
            6
        };
        self.status.push(fine.status.clone());
        self.labels.extend([PROJECT_VIEW, BIN, SHADE_VIEW]);
        self.steps.push(Box::new(move |encoder, stamp| {
            // Include clears with projection. Keep the existing order and
            // barriers in both the flat and two-level list implementations.
            let mark = |e: &mut Encoder, j| {
                if j == 2 || j == last - 1 || j == last {
                    stamp(e);
                }
            };
            if let Some(regions) = &coarse {
                trial.two.run(encoder, &frame, &fine, regions, mark);
            } else {
                trial.flat.run(encoder, &frame, &fine, mark);
            }
        }));
    }

    fn gather(
        &mut self,
        trial: &'a Trial,
        frame: Frame,
        mode: Mode,
        effect: &mut Effect,
        regions: bool,
    ) -> Buffer {
        let gpu = &trial.renderer.gpu;
        let b = &frame.batches[0];
        let active = effect[2] > 0.;
        let sweep;
        let project = if active && mode == Mode::Baked {
            sweep = uniform(gpu, &[effect[1], effect[2]]);
            self.bytes += sweep.size();
            *effect = Collection::projected(*effect).1;
            PointProjection::Sweep(&trial.alternate_projection, &sweep)
        } else {
            PointProjection::Default
        };
        let fine = trial
            .flat
            .prepare_level(&trial.renderer, &frame, 1 << 20, None, project);
        let coarse = regions.then(|| trial.two.prepare(&trial.renderer, &frame, &fine, 1 << 18));
        let n = frame.size.element_product() * SAMPLES;
        let data = storage(gpu, u64::from(n) * 16);
        self.bytes += frame.winners.size()
            + frame.colors.size()
            + data.size()
            + b.points.size()
            + b.params.size();
        if mode != Mode::Staged {
            self.bytes += b.poses.size();
        }
        let mut inputs = vec![(5, &frame.winners), (7, &data)];
        let collector = match mode {
            Mode::Baked => {
                inputs.push((6, &frame.colors));
                &trial.collect_projected
            }
            Mode::Late if !active => {
                inputs.extend([(0, &b.params), (2, &b.points)]);
                &trial.collect_static
            }
            _ => {
                inputs.extend([(0, &b.params), (6, &frame.colors)]);
                if mode == Mode::Late {
                    inputs.extend([(2, &b.points), (14, &b.poses)]);
                } else {
                    inputs.push((1, frame.staged_centres()));
                }
                &trial.collect[usize::from(mode == Mode::Late)]
            }
        };
        let group = bind(gpu, collector, &inputs);
        self.tiles(trial, frame, fine, coarse);
        self.pass(GATHER, collector, group, n.div_ceil(128));
        data
    }

    fn resolve(&mut self, trial: &'a Trial, hits: &[Buffer], effects: [Effect; 2], size: UVec2) {
        let gpu = &trial.renderer.gpu;
        let count = size.element_product();
        let out = storage(gpu, u64::from(count) * 16);
        let fx = uniform(gpu, &effects);
        let group = bind(
            gpu,
            &trial.resolve,
            &[
                (8, &hits[0]),
                (9, hits.last().unwrap()),
                (10, &fx),
                (11, &out),
            ],
        );
        self.bytes += out.size() + fx.size();
        self.pass(RESOLVE, &trial.resolve, group, count.div_ceil(128));
        self.outputs.push(out);
    }

    // Check fresh work and capacity outside the measured submission.
    fn check(&self, gpu: &RenderResources) -> Vec<Vec<Vec4>> {
        let mut e = gpu.0.create_command_encoder(&default());
        self.run(&mut e, &mut |_| {});
        gpu.1.submit([e.finish()]);
        for status in &self.status {
            assert_eq!(words(gpu, status), [0]);
        }
        self.outputs
            .iter()
            .map(|b| {
                let image = read::<Vec4>(gpu, b);
                assert!(image.iter().any(|p| p.w > 0.));
                image
            })
            .collect()
    }
}

fn uniform<T: bytemuck::Pod>(gpu: &RenderResources, value: &T) -> Buffer {
    gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: None,
        contents: bytemuck::bytes_of(value),
        usage: BufferUsages::UNIFORM,
    })
}

fn list_bytes(l: &Lists) -> u64 {
    l.cursors.size() + l.headers.size() + l.sums.size() + l.ids.size()
}

#[test]
#[ignore = "supervised release GPU timings, requires vanilla assets and Stage 1 draw CSVs"]
fn profile_surface_timing() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let root =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let xml = |name| std::fs::read_to_string(root.join(format!("{name}.xml"))).unwrap();
    let [agent, panda, cowboy] = [
        "soldier_agent_female",
        "costume_panda",
        "soldier_cowboy_pink",
    ]
    .map(|name| parse_voxel_model(&xml(name)).unwrap());
    let anim = parse_animation_asset(&xml("soldier_animations")).unwrap();
    let clip = &anim.clips[anim.name_to_index["running"]];
    let renderer = Rasteriser::build(grid::axes(), false);
    let gpu = renderer.gpu.clone();
    assert!(gpu.0.features().contains(
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
    ));
    let mut app = supervised(&gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let staged = Trial::new(renderer);
    let fused = Trial::new(Rasteriser::on_device(grid::axes(), true, gpu));
    let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
    supervision::admit_timing(&mut app, "matched-views").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    fixtures::scenes(
        &mut app,
        [&staged, &fused],
        [&agent, &panda, &cowboy],
        clip,
        pilot,
    );
    if !pilot {
        slots::compare(&mut app, &fused, &cowboy, clip);
        fixtures::grids(&mut app, [&staged, &fused]);
    }
    supervision::boundary(&mut app, "after").unwrap();
}
