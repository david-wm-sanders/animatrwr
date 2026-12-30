//! Plan 25 worker trials share playback rules and publish events in ECS order.
pub(crate) mod contiguous;
use super::*;
use crate::rotation::GuidePool;
use crate::{BoneBounds, VoxelRenderSettings, bounds::PosedCenters};
use bevy::{
    ecs::{batching::BatchingStrategy, entity::EntityHashMap},
    utils::Parallel,
};
use std::sync::Arc;

/// Actors per playback job. The staging mask has its own row count.
pub(crate) const PLAYBACK_BATCH_SIZE: usize = 16;

#[derive(Resource)]
pub(crate) struct WorkerBounds;

#[derive(Resource)]
pub(crate) struct StageRows;

#[derive(Default)]
struct Worker {
    sampler: PoseSampler,
    completed: Vec<AnimationFinished>,
    rows: usize,
    changed: usize,
}

#[derive(Resource)]
pub(crate) struct Workers {
    pub(crate) batch: usize,
    pub(crate) pool: Option<Arc<GuidePool>>,
    locals: Parallel<Worker>,
    pending: EntityHashMap<AnimationFinished>,
}

impl Default for Workers {
    fn default() -> Self {
        Self {
            batch: PLAYBACK_BATCH_SIZE,
            pool: None,
            locals: default(),
            pending: default(),
        }
    }
}

impl Workers {
    // Resident guide structs and owned vectors only, excluding scratch,
    // directory capacity, reference counts and allocation metadata.
    pub(crate) fn guide_stats(&mut self) -> (usize, usize, usize) {
        let mut builds = 0;
        let mut count = 0;
        let mut bytes = 0;
        for worker in self.locals.iter_mut() {
            builds += worker.sampler.builds;
            let (n, size) = worker.sampler.payload_stats();
            count += n;
            bytes += size;
        }
        if let Some(pool) = &self.pool {
            (count, bytes) = pool.stats();
        }
        (builds, count, bytes)
    }

    // Called outside timed sections. Idle workers can still retain guides.
    pub(crate) fn stats(&mut self) -> (usize, usize, usize, usize) {
        let mut active = 0;
        let mut rows = 0;
        let mut samplers = Vec::new();
        for worker in self.locals.iter_mut() {
            active += usize::from(worker.rows > 0);
            rows += worker.rows;
            samplers.push(&worker.sampler);
        }
        let (guides, bytes) = PoseSampler::cache_stats(&samplers);
        (active, rows, guides, bytes)
    }
}

impl Worker {
    fn new(settings: RotationSettings, pool: Option<&Arc<GuidePool>>) -> Self {
        let mut sampler = PoseSampler::new(settings);
        sampler.pool = pool.cloned();
        Self {
            sampler,
            ..default()
        }
    }
}

fn begin(
    locals: &mut Parallel<Worker>,
    pool: &mut Option<Arc<GuidePool>>,
    settings: RotationSettings,
) {
    if let Some(shared) = pool.as_mut() {
        Arc::get_mut(shared).unwrap().configure(settings);
    }
    for worker in locals.iter_mut() {
        worker.rows = 0;
        worker.changed = 0;
        worker.sampler.configure(settings);
        worker.sampler.pool.clone_from(pool);
    }
}

fn publish(locals: &mut Parallel<Worker>, pool: &mut Option<Arc<GuidePool>>) {
    if let Some(shared) = pool {
        for worker in locals.iter_mut() {
            worker.sampler.pool = None;
        }
        let shared = Arc::get_mut(shared).unwrap();
        for worker in locals.iter_mut() {
            shared.publish(&mut worker.sampler);
        }
        shared.finish();
    }
}

// The standalone rasteriser owns a contiguous output instead of ECS roots.
// Reuse exactly the same guide lifetime and publication as the live query.
impl Workers {
    pub(crate) fn fill_ranges(
        &mut self,
        mut poses: &mut [crate::poses::Pose],
        fill: impl Fn(&mut PoseSampler, usize, &mut [crate::poses::Pose]) + Sync + Send,
    ) {
        use bevy::tasks::{ComputeTaskPool, ParallelSliceMut};
        let settings = RotationSettings::default();
        begin(&mut self.locals, &mut self.pool, settings);
        poses.par_chunk_map_mut(ComputeTaskPool::get(), self.batch, |part, rows| {
            let mut worker = self
                .locals
                .borrow_local_mut_or(|| Worker::new(settings, self.pool.as_ref()));
            worker.rows += rows.len();
            fill(&mut worker.sampler, part * self.batch, rows);
        });
        publish(&mut self.locals, &mut self.pool);
    }
}

type WorkerActor<'a> = (
    PlaybackActor,
    Option<(Ref<'a, BoneBounds>, &'a mut PosedCenters)>,
);

struct Frame<'a, 'w> {
    playback: &'a Playback<'w>,
    refresh: bool,
    bypass: bool,
    bypass_changed: bool,
}

impl Frame<'_, '_> {
    fn evaluate(
        &self,
        worker: &mut Worker,
        ((actor, policy, state), bounds): bevy::ecs::query::QueryItem<'_, '_, WorkerActor<'_>>,
        destination: Option<(&mut crate::poses::Pose, bool)>,
    ) -> bool {
        let (entity, mut pose, player, set, model, transition) = actor;
        worker.rows += 1;
        let actor = (entity, pose.reborrow(), player, set, model, transition);
        if let Some(message) =
            self.playback
                .step(&mut worker.sampler, (actor, policy, state), self.refresh)
        {
            worker.completed.push(message);
        }
        let edited = pose.is_changed();
        worker.changed += usize::from(edited);
        let changed = self.bypass_changed || (!self.bypass && edited);
        let matrices = if self.bypass {
            &[Mat4::IDENTITY; bevy_rwr_assets::MAX_BONES]
        } else {
            &pose.skin_matrices
        };
        if let Some((boxes, mut centers)) = bounds
            && (centers.is_added() || boxes.is_changed() || changed)
        {
            profile::REBUILDS.record();
            centers.0 = boxes.posed(matrices);
        }
        if let Some((row, refresh)) = destination
            && (changed || refresh)
        {
            profile::COMPARES.record();
            if row != matrices {
                *row = *matrices;
                profile::WRITES.record();
                return true;
            }
        }
        false
    }
}

// H.5 trial. Use the last completed update to avoid an extra ECS scan.
// A pose edited before playback also counts as work. A wrong prediction
// only changes the executor, never which characters advance or resample.
#[derive(Resource)]
pub(crate) struct Demand {
    enter: usize,
    leave: usize,
    pub(crate) parallel: bool,
    pub(crate) changed: usize,
}

impl Demand {
    pub(crate) fn new(enter: usize, leave: usize) -> Self {
        assert!(enter >= leave && leave > 0);
        Self {
            enter,
            leave,
            parallel: false,
            changed: 0,
        }
    }

    fn choose(&mut self) -> bool {
        let threshold = if self.parallel {
            self.leave
        } else {
            self.enter
        };
        self.parallel = self.changed >= threshold;
        self.parallel
    }
}

#[test]
fn demand_hysteresis_uses_previous_updates() {
    let mut selector = Demand::new(512, 384);
    let modes = [0, 511, 512, 511, 384, 383, 384, 512].map(|n| {
        selector.changed = n;
        selector.choose()
    });
    assert_eq!(modes, [false, false, true, true, true, false, false, true]);
}

pub(crate) fn animate_parallel(
    playback: Playback,
    mut previous: Local<(RotationSettings, bool)>,
    mut workers: ResMut<Workers>,
    mut finished: MessageWriter<AnimationFinished>,
    settings: Option<Res<VoxelRenderSettings>>,
    mut query: Query<WorkerActor>,
    mut demand: Option<ResMut<Demand>>,
) {
    let _timer = profile::PLAYBACK.start();
    let refresh = playback.refresh_required(previous.0, &mut previous.1);
    previous.0 = playback.settings();
    let Workers {
        batch,
        pool,
        locals,
        pending,
    } = &mut *workers;
    let strategy = if *batch == 0 {
        BatchingStrategy::default()
    } else {
        BatchingStrategy::fixed(*batch)
    };
    let frame = Frame {
        playback: &playback,
        refresh,
        bypass: settings.as_ref().is_some_and(|s| s.bypass_skinning),
        bypass_changed: settings.as_ref().is_some_and(DetectChanges::is_changed),
    };
    let settings = playback.settings();
    begin(locals, pool, settings);
    // Keep one system and its change ticks, guide caches and completion
    // ordering live across switches. Only change how we traverse this query.
    let local = || locals.borrow_local_mut_or(|| Worker::new(settings, pool.as_ref()));
    if demand.as_deref_mut().is_none_or(Demand::choose) {
        query
            .par_iter_mut()
            .batching_strategy(strategy)
            .for_each_init(local, |worker, actor| {
                frame.evaluate(worker, actor, None);
            });
    } else {
        let mut worker = local();
        for actor in &mut query {
            frame.evaluate(&mut worker, actor, None);
        }
    }
    if let Some(mut demand) = demand {
        demand.changed = locals.iter_mut().map(|w| w.changed).sum();
    }

    publish(locals, pool);
    finish(
        locals,
        pending,
        &mut finished,
        query.iter().map(|(((entity, ..), ..), _)| entity),
    );
}

fn finish(
    locals: &mut Parallel<Worker>,
    pending: &mut EntityHashMap<AnimationFinished>,
    finished: &mut MessageWriter<AnimationFinished>,
    order: impl Iterator<Item = Entity>,
) {
    // A thread's completion order has no relation to ECS iteration order.
    // Only revisit the query on frames where at least one clip ended.
    for worker in locals.iter_mut() {
        for message in worker.completed.drain(..) {
            assert!(pending.insert(message.entity, message).is_none());
        }
    }
    if !pending.is_empty() {
        for entity in order {
            if let Some(message) = pending.remove(&entity) {
                finished.write(message);
                if pending.is_empty() {
                    break;
                }
            }
        }
        assert!(pending.is_empty());
    }
}

// Select the pool once per benchmark process. Bevy's pool is global.
pub(crate) fn trial() -> Option<usize> {
    use bevy::tasks::{ComputeTaskPool, TaskPoolBuilder};
    let count: usize = std::env::var("RWR_POSE_WORKERS").unwrap().parse().unwrap();
    assert!(count > 0);
    let pool = ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(count).build());
    assert_eq!(
        pool.thread_num(),
        count,
        "use bevy/multi_threaded and a fresh test process"
    );
    match std::env::var("RWR_POSE_BATCH").unwrap().as_str() {
        "serial" => None,
        "auto" => Some(0),
        n => Some(n.parse().unwrap()),
    }
}

#[test]
fn completions_follow_query_order() {
    use crate::plugin_tests::{arm, clips};
    use bevy::tasks::{ComputeTaskPool, TaskPool};
    ComputeTaskPool::get_or_init(TaskPool::new);
    let mut world = World::new();
    let mut models = Assets::default();
    let model = models.add(arm());
    let mut animations = Assets::default();
    let mut library = clips();
    library.clips[0].looped = false;
    let duration = library.clips[0].end_time;
    let clips = animations.add(library);
    world.insert_resource(models);
    world.insert_resource(animations);
    world.init_resource::<Time>();
    world
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_millis(20));
    world.init_resource::<Messages<AnimationFinished>>();
    world.init_resource::<Workers>();
    world.resource_mut::<Workers>().batch = 8;
    let mut expected = Vec::new();
    // Put every other player in a different table. Serial order then differs
    // from entity allocation order even when workers happen to finish in order.
    for i in 0..256 {
        let mut actor = world.spawn((
            SkeletonData::default(),
            VoxelModelRef(model.clone()),
            AnimationSet(clips.clone()),
            ClipTransition::default(),
            AnimationPlayer {
                clip_name: "swing".into(),
                time: if i % 3 == 0 { 0. } else { duration - 0.01 },
                speed: 1.,
                playing: true,
            },
        ));
        if i % 2 != 0 {
            actor.insert(Transform::IDENTITY);
        }
    }
    for (entity, _, player, ..) in world.query::<Actor>().iter(&world) {
        if player.time > 0. {
            expected.push(entity);
        }
    }
    for _ in 0..2 {
        world.run_system_cached(animate_parallel).unwrap();
        let messages: Vec<_> = world
            .resource_mut::<Messages<AnimationFinished>>()
            .drain()
            .map(|message| {
                assert_eq!(message.clip_name, "swing");
                message.entity
            })
            .collect();
        assert_eq!(messages, expected);
        expected.clear();
    }
}
