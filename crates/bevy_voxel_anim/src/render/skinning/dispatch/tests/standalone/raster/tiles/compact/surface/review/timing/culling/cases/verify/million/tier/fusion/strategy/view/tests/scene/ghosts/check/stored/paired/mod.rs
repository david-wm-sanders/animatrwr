//! 9.4F.4. Compare consumers inside the same Bevy update. Profile
//! separately, verify images before timing, drain status afterwards.
use super::*;
use bevy_msaa_oit::experimental::{BatchObserver, StatusBatch};
use measure::Case as FixtureCase;
use scale::atlas::producer::{
    Bins,
    matched::{Dense, Prepared, Surface},
};
use std::time::Instant;
mod direct;
mod timing;
mod trial;
use timing::{Phase, Stamp};

struct Actor {
    tier: Tier,
    position: Vec3,
    paint_offset: Option<(Buffer, u64)>,
    sampler: crate::PoseSampler,
    bones: Buffer,
    scratch: Scratch,
    batch: Batch,
    bins: Prepared,
    surface: Surface,
}

impl Actor {
    fn new(pipes: &Pipelines, kernels: &Bins, dense: &Dense, tier: Tier, position: Vec3) -> Self {
        let r = &pipes.renderer;
        let gpu = &r.gpu;
        let fixture = &tier.case.fixture;
        let pose = [Mat4::IDENTITY; MAX_BONES];
        let draws = tier.draws(&[pose]);
        assert_eq!(draws.len(), 1);
        let scratch = Scratch::with_layers(r, &fixture.points, &draws, 1, 1);
        let bones = writable(gpu, size_of_val(&pose) as u64);
        let trial = tier.trials[0];
        let mut batch = Batch::new(
            pipes,
            &scratch,
            &bones,
            &draws,
            trial.batch,
            tier.job_capacity(),
            None,
        );
        batch.chunks.select(&fixture.jobs, trial.chunk);
        let bins = Prepared::new(gpu, kernels, tier.size, &scratch.records[0]);
        let jobs = r.storage(bytemuck::cast_slice(&fixture.jobs));
        let surface = dense.actor(gpu, &bins, &jobs, &scratch.points);
        Self {
            tier,
            position,
            paint_offset: None,
            sampler: default(),
            bones,
            scratch,
            batch,
            bins,
            surface,
        }
    }

    // A short deterministic run cycle with lateral movement. A fixed
    // camera lets the hardware and compute attachments share one view.
    fn pose(&mut self, step: u32) -> Vec<Instance> {
        let case = &self.tier.case;
        let t = f32::from(u16::try_from(step).unwrap()) / 40.;
        let pose = case
            .fixture
            .sample_poses(&mut self.sampler, &case.model, &case.clip, t)
            .next()
            .unwrap();
        let mut draws = self.tier.draws(&[pose]);
        draws[0].world = Mat4::from_translation(self.position + Vec3::X * (t * 12.).sin() * 2.);
        draws
    }

    fn bounds(&mut self) -> URect {
        (0..trial::STEPS)
            .map(|step| {
                let draws = self.pose(step);
                let scenes = self.tier.scenes(0, &draws, true, &mut Cpu::default());
                padded_bounds(&scenes[0])
            })
            .reduce(|a, b| a.union(b))
            .unwrap()
    }

    fn rebuild(&mut self, pipes: &Pipelines, e: &mut CommandEncoder, step: u32) {
        let draws = self.pose(step);
        let mut cpu = Cpu::default();
        let scenes = self.tier.scenes(0, &draws, true, &mut cpu);
        let scene = &scenes[0];
        let gpu = &pipes.renderer.gpu;
        gpu.1
            .write_buffer(&self.bones, 0, bytemuck::cast_slice(&draws[0].pose));
        let paint = self
            .tier
            .actor_paint(&scene.views[0].camera, &draws[0], 0, 0);
        let (target, offset) = if let Some((target, at)) = &self.paint_offset {
            // The range projector clears its entire normal scratch for a
            // rejected actor. This experiment admits visible ranks only.
            assert!(scene.visible.has(1, 0));
            (target, *at)
        } else {
            (&self.bins.data[4], 0)
        };
        gpu.1
            .write_buffer(target, offset, bytemuck::cast_slice(&paint));
        let replay = self.batch.prepare(
            pipes,
            &self.scratch,
            scene,
            &self.tier.case.fixture.jobs,
            &mut cpu,
        );
        replay.run(e, &mut |_| {});
        self.bins.run(e);
    }
}

struct Pair {
    direct: Option<direct::Target>,
    redirected: bool,
    actors: Vec<Actor>,
    dense: Dense,
    pages: Pages,
    demand: Demand,
    _grant: budget::Grant,
    _other: Lease,
    mode: Mode,
    step: u32,
    frames: u32,
    producer: Vec<f64>,
    flags: Buffer,
    timed: bool,
    calls: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Frozen,
    Fixed,
    Motion,
}

#[derive(Component)]
struct Matched(Mutex<Pair>);
#[derive(Component)]
struct Consumer<const STORE: bool, const CACHE: bool>;

impl<const STORE: bool, const CACHE: bool> FragmentProvider for Consumer<STORE, CACHE> {
    const BINDINGS: Bindings = Stored::BINDINGS;
    const CPU_REPLAY: QueueReplay = QueueReplay::Eight;
    const GATHER: Gather = gather_pair::<STORE>;
    const STANDALONE: Standalone = |_, _, _| panic!("mixed path required");
    fn shader() -> String {
        if STORE {
            Stored::shader()
        } else {
            measure::Timed::<CACHE>::shader()
        }
    }
}

fn gather_pair<const STORE: bool>(
    world: &World,
    id: Entity,
    e: &mut CommandEncoder,
    layout: &Layout,
) -> Group {
    let mut pair = world.get::<Matched>(id).unwrap().0.lock().unwrap();
    let pipes = &world.resource::<Host>().pipes;
    let device = world.resource::<RenderDevice>();
    let step = pair.step;
    let stamp = |e: &mut CommandEncoder, phase| Stamp::mark(world, e, phase);
    let start = Instant::now();
    stamp(e, Phase::Begin);
    if pair.mode != Mode::Frozen {
        for actor in &mut pair.actors {
            actor.rebuild(pipes, e, step);
        }
        pair.calls += count(pair.actors.len());
    }
    stamp(e, Phase::Produced);
    if pair.timed {
        pair.producer.push(start.elapsed().as_secs_f64() * 1e6);
        for (index, actor) in pair.actors.iter().enumerate() {
            let slot = pair.frames * count(pair.actors.len()) + count(index);
            e.copy_buffer_to_buffer(&actor.bins.status, 0, &pair.flags, u64::from(slot) * 4, 4);
        }
        pair.frames += 1;
        if pair.mode == Mode::Motion {
            pair.step = pair.frames % trial::STEPS;
        }
    }
    if STORE {
        for (index, actor) in pair.actors.iter().enumerate() {
            actor.surface.shade(e);
            stamp(e, Phase::Shaded);
            actor.surface.outline(e);
            stamp(e, Phase::Filtered);
            pair.pages.gather_actor(e, index, &pair.dense.saved);
            stamp(e, Phase::Gathered);
        }
        pair.pages.bind(device, layout)
    } else {
        let cloud = &pair.demand;
        let inputs = if pair.redirected {
            &pair.direct.as_ref().unwrap().replay
        } else {
            let mut offset = 20 * pair.actors.len() as u64;
            for actor in &pair.actors {
                for buffer in &actor.bins.data {
                    e.copy_buffer_to_buffer(buffer, 0, &cloud.inputs, offset, buffer.size());
                    offset += buffer.size();
                }
            }
            assert_eq!(offset.max(20), cloud.inputs.size());
            &cloud.inputs
        };
        stamp(e, Phase::Packed);
        device.create_bind_group(
            "Matched replay",
            layout,
            &BindGroupEntries::sequential((
                cloud.offsets.as_entire_binding(),
                cloud.regions.as_entire_binding(),
                inputs.as_entire_binding(),
            )),
        )
    }
}
