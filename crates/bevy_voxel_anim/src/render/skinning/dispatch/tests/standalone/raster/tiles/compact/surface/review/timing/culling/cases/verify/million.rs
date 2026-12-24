//! 8B.4. One workload per supervised child. The four phases are rebuilt
//! for every frame. Only fixed-capacity GPU resources survive the drain.
mod bindings;
mod check;
mod table;
mod tier;
use super::*;
use clock::{Clock, N, WARM};
use preflight::{CEILING, HD};
use scale::{
    Geometry, Shape,
    atlas::{
        live::{Live, Plan, stream::ProjectCount},
        single_page_bytes,
    },
    fixture::Fixture,
};

const PHASE_COUNT: usize = 4;
const LABELS: [usize; 5] = [SKIN, PROJECT_VIEW, BIN, SHADE_VIEW, RESOLVE];

#[derive(Clone, Copy, PartialEq)]
enum Motion {
    Fixed,
    Camera,
    Actor,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Fresh,
    Persistent,
    Table,
    Batched,
}

struct Case {
    mode: Mode,
    motion: Motion,
    name: String,
    fixture: Fixture,
    model: VoxelModelAsset,
    clip: AnimationClip,
    overlap: bool,
}

impl Case {
    fn load() -> Self {
        let (model, clip) = running_cowboy();
        let name = std::env::var("RWR_SCALE").unwrap();
        let overlap = name.ends_with("-overlap");
        let base = name.strip_suffix("-overlap").unwrap_or(&name);
        let fixture = if name == "Vanilla" {
            Fixture::vanilla(&model)
        } else {
            let (shape, geometry) = base.split_once('-').unwrap();
            let shape = match shape {
                "Dense" => Shape::Dense,
                "Many" => Shape::Many,
                _ => panic!("unknown shape"),
            };
            let geometry = match geometry {
                "Shared" => Geometry::Shared,
                "Synchronised" => Geometry::Synchronised,
                "Unique" => Geometry::Unique,
                _ => panic!("unknown geometry"),
            };
            Fixture::million(shape, geometry)
        };
        let mode = match std::env::var("RWR_SCALE_BINDINGS").as_deref() {
            Ok("persistent") => Mode::Persistent,
            Ok("table") => Mode::Table,
            Ok("batched") => Mode::Batched,
            Err(_) | Ok("fresh") => Mode::Fresh,
            _ => panic!("unknown projection binding mode"),
        };
        let motion = match std::env::var("RWR_SCALE_MOTION").as_deref() {
            Err(_) | Ok("fixed") => Motion::Fixed,
            Ok("camera") => Motion::Camera,
            Ok("actor") => Motion::Actor,
            _ => panic!("unknown motion"),
        };
        Self {
            mode,
            motion,
            name,
            fixture,
            model,
            clip,
            overlap,
        }
    }

    fn seconds(&self, frame: usize) -> f32 {
        f32::from(u16::try_from(frame % PHASE_COUNT).unwrap()) * 0.25 * self.clip.end_time
            / self.clip.speed
    }

    fn animate(&self, sampler: &mut crate::PoseSampler, frame: usize) -> Vec<[Mat4; MAX_BONES]> {
        self.fixture
            .animate(sampler, &self.model, &self.clip, self.seconds(frame))
    }

    fn scene<'a>(&self, draws: &'a mut [Instance], step: usize) -> Scene<'a> {
        // The same four steps drive preflight, validation and measurement.
        // Keep phase zero identical to the established camera and transforms.
        let shift = [0., 0.5, -0.5, 0.25][step % PHASE_COUNT];
        let mut camera = preflight::camera();
        match self.motion {
            Motion::Fixed => {}
            Motion::Camera => camera.view.translation.x += shift,
            Motion::Actor => draws[draws.len() / 2].world.w_axis.x += shift,
        }
        let scene = Scene::new(
            draws,
            posed_bounds(draws, &self.fixture.bounds),
            vec![View::new(camera, vec![true; draws.len()])],
        );
        // This comparison intentionally keeps every point. Reject changes
        // in visibility instead of timing an incomplete workload.
        assert_eq!(scene.counts(0).0, draws.len());
        scene
    }

    fn plan(&self, gpu: &RenderResources, scene: &Scene, pose_bytes: u64) -> (Plan, u64) {
        let requests: Vec<_> = (0..scene.draws.len())
            .map(|i| paged::request(scene, i))
            .collect();
        let (tiles, bytes) = single_page_bytes(
            HD,
            &requests,
            size_of_val(&*self.fixture.packed) as u64,
            pose_bytes,
            CEILING,
        )
        .unwrap();
        // Charge one head per screen tile and one link per actor tile,
        // plus 1 MiB for queries, frame status history and small uniforms.
        let extra =
            4 * u64::from(HD.map(|v| v.div_ceil(SIDE)).element_product()) + tiles * 8 + (1 << 20);
        assert!(bytes + extra <= CEILING);
        (Plan::new(HD, &requests, &gpu.0.limits()), bytes + extra)
    }
}

// Boundaries relative to the frame start. Only profile_projection_setup
// collects them. Report after the last drain to keep I/O out of the replay.
#[derive(Default)]
struct Setup {
    view_end: u128,
    lists_end: u128,
    page_upload_end: u128,
    jobs_end: u128,
    job_upload_end: u128,
    projection_end: u128,
    projection: ProjectionCosts,
    dispatches: u32,
}

impl Setup {
    fn report(&self, sample: usize, pose_end: u128, encode_end: u128) {
        let uploads =
            (self.page_upload_end - self.lists_end) + (self.job_upload_end - self.jobs_end);
        let p = &self.projection;
        eprintln!(
            "setup,{sample},{},{},{},{},{},{},{},{},{},{},{},{}",
            self.view_end - pose_end,
            self.lists_end - self.view_end,
            self.jobs_end - self.page_upload_end,
            uploads,
            self.projection_end - self.job_upload_end,
            encode_end - self.projection_end,
            encode_end - pose_end,
            p.uniforms.ns,
            p.groups.ns,
            p.uniforms.calls,
            p.groups.calls,
            self.dispatches,
        );
    }
}

enum Projection {
    Fresh,
    Persistent(bindings::Persistent),
    Table(table::Table),
}

struct Run {
    scratch: Scratch,
    projection: Projection,
    bones: Buffer,
    jobs: Buffer,
    skin: BindGroup,
    live: Live,
    status: Buffer,
}

fn writable(gpu: &RenderResources, bytes: u64) -> Buffer {
    gpu.0.create_buffer(&BufferDescriptor {
        label: None,
        size: bytes,
        mapped_at_creation: false,
        usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST | BufferUsages::STORAGE,
    })
}

impl Run {
    fn prepare(case: &Case, pipes: &Pipelines) -> Self {
        let r = &pipes.renderer;
        let gpu = &r.gpu;
        let fixture = &case.fixture;
        let mut sampler = crate::PoseSampler::default();
        let mut plans = Vec::new();
        for i in 0..PHASE_COUNT {
            let poses = case.animate(&mut sampler, i);
            let mut draws = fixture.draws(&poses, case.overlap);
            let scene = case.scene(&mut draws, i);
            plans.push(case.plan(gpu, &scene, size_of_val(poses.as_slice()) as u64));
        }
        let (plan, bytes) = plans.into_iter().max_by_key(|(p, _)| p.bytes()).unwrap();
        eprintln!("capacity,{},{bytes},{}", case.name, plan.bytes());
        let poses = case.animate(&mut sampler, 0);
        let draws = fixture.draws(&poses, case.overlap);
        let scratch = Scratch::new(r, &fixture.points, &draws, 1);
        let bones = writable(gpu, size_of_val(poses.as_slice()) as u64);
        let jobs = writable(gpu, size_of_val(fixture.jobs.as_slice()) as u64);
        let skin = bind(
            gpu,
            r.skin.as_ref().unwrap(),
            &[
                (0, &scratch.points),
                (1, &bones),
                (2, &jobs),
                (3, &scratch.centres),
            ],
        );
        let live = Live::new(r, plan, &scratch.points, &jobs, &scratch.records[0]);
        let status = writable(gpu, u64::from(count(WARM + 2 * N)) * 4);
        let projection = match case.mode {
            Mode::Fresh => Projection::Fresh,
            Mode::Persistent => {
                Projection::Persistent(bindings::Persistent::new(pipes, &scratch, &draws))
            }
            Mode::Table | Mode::Batched => {
                table::Table::new(pipes, &scratch, &draws, case.mode == Mode::Batched).map_or_else(
                    || {
                        eprintln!(
                            "Table unsupported for this page, falling back to fresh projection"
                        );
                        Projection::Fresh
                    },
                    Projection::Table,
                )
            }
        };
        Self {
            scratch,
            projection,
            bones,
            jobs,
            skin,
            live,
            status,
        }
    }

    fn encode<'p, const TRACE: bool>(
        &mut self,
        pipes: &'p Pipelines,
        case: &Case,
        scene: &Scene,
        mut poses: Vec<[Mat4; MAX_BONES]>,
        step: usize,
        now: Instant,
    ) -> (Replay<'p>, Setup) {
        let mut setup = Setup::default();
        if TRACE {
            setup.view_end = now.elapsed().as_nanos();
        }
        let gpu = &pipes.renderer.gpu;
        let (plan, _) = case.plan(gpu, scene, self.bones.size());
        self.live.update(gpu, plan, || {
            if TRACE {
                setup.lists_end = now.elapsed().as_nanos();
            }
        });
        if TRACE {
            setup.page_upload_end = now.elapsed().as_nanos();
        }
        // Exercise changing pose addresses without changing the rendered
        // phase. The synchronised control always uses the single slot.
        let mut jobs = case.fixture.jobs.clone();
        let shift = step % poses.len();
        poses.rotate_right(shift);
        for job in &mut jobs {
            job[3] = count((job[3] as usize + shift) % poses.len());
        }
        if TRACE {
            setup.jobs_end = now.elapsed().as_nanos();
        }
        gpu.1
            .write_buffer(&self.bones, 0, bytemuck::cast_slice(&poses));
        gpu.1
            .write_buffer(&self.jobs, 0, bytemuck::cast_slice(&jobs));
        if TRACE {
            setup.job_upload_end = now.elapsed().as_nanos();
        }
        let mut replay = Replay::default();
        replay.pass(
            SKIN,
            pipes.renderer.skin.as_ref().unwrap(),
            self.skin.clone(),
            count(jobs.len()),
        );
        let before = replay.calls;
        match &mut self.projection {
            Projection::Persistent(slots) => {
                slots.project(pipes, &self.scratch, scene, &mut replay);
            }
            Projection::Table(table) => table.project(pipes, &self.scratch, scene, &mut replay),
            Projection::Fresh => {
                setup.projection = self.scratch.prepare_projection::<TRACE>(
                    &mut replay,
                    pipes,
                    scene.draws,
                    &scene.views,
                    &scene.visible,
                    ProjectionMode::Normal,
                );
            }
        }
        if TRACE {
            setup.dispatches = replay.calls - before;
            setup.projection_end = now.elapsed().as_nanos();
        }
        (replay, setup)
    }

    fn execute<const TRACE: bool>(&mut self, app: &mut App, pipes: &Pipelines, case: &Case) {
        let gpu = &pipes.renderer.gpu;
        let mut sampler = crate::PoseSampler::default();
        let mut clock = Clock::phases(gpu, LABELS.to_vec());
        let mut cpu = Vec::new();
        let mut setups = Vec::new();
        let start = gpu_benchmark::completed(app);
        for step in 0..WARM + 2 * N {
            let detailed = step >= WARM + N;
            let sample = step.saturating_sub(WARM) % N;
            let base = sample * (LABELS.len() + 3) + usize::from(detailed) * 2;
            let stamp = |e: &mut Encoder, index| {
                if step >= WARM {
                    e.write_timestamp(&clock.queries, count(base + index));
                }
            };
            let now = Instant::now();
            let poses = case.animate(&mut sampler, step);
            let pose_ns = now.elapsed().as_nanos();
            let mut draws = case.fixture.draws(&poses, case.overlap);
            let scene = case.scene(&mut draws, step);
            let (replay, setup) = self.encode::<TRACE>(pipes, case, &scene, poses, step, now);
            let mut e = gpu.0.create_command_encoder(&default());
            stamp(&mut e, 0);
            let mut index = 0;
            let mut mark = |e: &mut Encoder| {
                index += 1;
                if detailed {
                    stamp(e, index);
                }
            };
            replay.run(&mut e, &mut mark);
            self.live.draw(&mut e, mark);
            assert_eq!(index, LABELS.len());
            if !detailed {
                stamp(&mut e, 1);
            }
            self.live.log_status(&mut e, &self.status, count(step));
            let command = e.finish();
            let encode_ns = now.elapsed().as_nanos();
            gpu.1.submit([command]);
            app.update();
            let wall = now.elapsed().as_nanos();
            if (WARM..WARM + N).contains(&step) {
                clock.wall.push(wall);
                cpu.push((pose_ns, encode_ns));
            } else if TRACE && detailed {
                setups.push((setup, pose_ns, encode_ns));
            }
            if step < PHASE_COUNT {
                check::verify(self, gpu, case, step);
            }
        }
        assert_eq!(gpu_benchmark::completed(app) - start, count(WARM + 2 * N));
        assert!(words(gpu, &self.status).iter().all(|&s| s == 0));
        for (sample, (pose, encode)) in cpu.iter().enumerate() {
            eprintln!("cpu,{sample},{pose},{encode}");
        }
        if TRACE {
            assert_eq!(setups.len(), N);
            eprintln!(
                "setup_columns,sample,view_ns,lists_ns,jobs_ns,uploads_ns,projection_ns,encoding_ns,total_ns,uniform_ns,bind_ns,uniforms,groups,dispatches"
            );
            for (sample, (setup, pose, encode)) in setups.iter().enumerate() {
                setup.report(sample, *pose, *encode);
            }
        }
        let label = match &self.projection {
            Projection::Fresh => "live",
            Projection::Persistent(slots) => {
                slots.report(case.motion);
                "persistent"
            }
            Projection::Table(table) => {
                table.report();
                if case.mode == Mode::Batched {
                    "batched"
                } else {
                    "table"
                }
            }
        };
        clock.report(gpu, &case.name, if TRACE { "cpu-setup" } else { label });
    }
}

#[test]
#[ignore = "supervised release one-page throughput, one RWR_SCALE case per process"]
fn profile_million_points() {
    measure::<false>();
}

#[test]
#[ignore = "8B.6a supervised CPU attribution only, exclude from throughput comparisons"]
fn profile_projection_setup() {
    measure::<true>();
}

fn measure<const TRACE: bool>() {
    profile(|app, pipes| {
        let case = Case::load();
        let mut run = Run::prepare(&case, pipes);
        run.execute::<TRACE>(app, pipes, &case);
    });
}
