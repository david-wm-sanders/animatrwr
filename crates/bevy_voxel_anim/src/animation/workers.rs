//! One sampler per participating thread. Only completed clips need an ordered merge.
use super::{AnimationFinished, Playback, PlaybackActor, PoseSampler};
use bevy::prelude::*;
use bevy::{ecs::entity::EntityHashMap, utils::Parallel};

/// Actors per playback job. The staging mask has its own row count.
pub(crate) const PLAYBACK_BATCH_SIZE: usize = 16;

#[derive(Default)]
pub(crate) struct Worker {
    pub(super) sampler: PoseSampler,
    pub(super) completed: Vec<AnimationFinished>,
    #[cfg(test)]
    pub(super) rows: usize,
    #[cfg(test)]
    pub(super) changed: usize,
}

impl Worker {
    pub(super) fn step(
        &mut self,
        playback: &Playback,
        actor: bevy::ecs::query::QueryItem<'_, '_, PlaybackActor>,
        refresh: bool,
    ) {
        if let Some(message) = playback.step(&mut self.sampler, actor, refresh) {
            self.completed.push(message);
        }
    }
}

#[cfg(all(feature = "parallel-playback", not(target_arch = "wasm32")))]
pub(crate) fn animate(
    playback: Playback,
    mut previous: Local<(crate::RotationSettings, bool)>,
    mut locals: Local<Parallel<Worker>>,
    mut pending: Local<EntityHashMap<AnimationFinished>>,
    mut finished: MessageWriter<AnimationFinished>,
    mut query: Query<PlaybackActor>,
) {
    use bevy::ecs::batching::BatchingStrategy;

    let settings = playback.settings();
    let refresh = playback.refresh_required(previous.0, &mut previous.1);
    previous.0 = settings;
    // Idle threads can rejoin later. Invalidate their old guides too.
    for worker in locals.iter_mut() {
        worker.sampler.configure(settings);
    }
    query
        .par_iter_mut()
        .batching_strategy(BatchingStrategy::fixed(PLAYBACK_BATCH_SIZE))
        .for_each_init(
            || {
                locals.borrow_local_mut_or(|| Worker {
                    sampler: PoseSampler::new(settings),
                    ..default()
                })
            },
            |worker, actor| worker.step(&playback, actor, refresh),
        );
    finish(
        &mut locals,
        &mut pending,
        &mut finished,
        query.iter().map(|((entity, ..), ..)| entity),
    );
}

pub(super) fn finish(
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
