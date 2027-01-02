//! H.3, rendered actors only. Borrow components for one update and gather
//! descriptors in query order. Particle arrays and palettes stay in the ECS.
use super::*;
use crate::poses::{Pose, PoseSlot, PoseTable, staging};
use bevy::{
    ecs::system::SystemParam,
    render::storage::ShaderBuffer,
    tasks::{ComputeTaskPool, ParallelSliceMut},
};

#[derive(Resource)]
pub(crate) enum Contiguous {
    Gather,
    Fused,
}

#[derive(SystemParam)]
pub(crate) struct Output<'w> {
    mode: Res<'w, Contiguous>,
    table: Res<'w, PoseTable>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
    settings: Res<'w, VoxelRenderSettings>,
}

pub(crate) fn animate(
    playback: Playback,
    mut previous: Local<(RotationSettings, bool)>,
    mut workers: ResMut<Workers>,
    mut finished: MessageWriter<AnimationFinished>,
    mut output: Output,
    mut query: Query<(WorkerActor, Ref<PoseSlot>)>,
) {
    let _timer = profile::PLAYBACK.start();
    let frame = Frame {
        playback: &playback,
        refresh: playback.refresh_required(previous.0, &mut previous.1),
        bypass: output.settings.bypass_skinning,
        bypass_changed: output.settings.is_changed(),
    };
    let settings = playback.settings();
    previous.0 = settings;
    let Workers {
        batch,
        pool,
        locals,
        pending,
    } = &mut *workers;
    begin(locals, pool, settings);

    let gather = profile::GATHER.start();
    let fused = matches!(*output.mode, Contiguous::Fused);
    let mut buffer =
        (fused && !query.is_empty()).then(|| staging::prepare(&output.table, &mut output.buffers));
    let mut rows = buffer.as_mut().map(|(asset, initialized)| {
        let rows = asset
            .bypass_change_detection()
            .cast_slice_mut::<Pose>()
            .unwrap();
        (rows.iter_mut().map(Some).collect::<Vec<_>>(), *initialized)
    });
    let mut jobs = query
        .iter_mut()
        .map(|(actor, slot)| {
            let destination = rows
                .as_mut()
                .map(|(rows, initialized)| staging::destination(rows, &slot, *initialized));
            Some((actor, destination))
        })
        .collect::<Vec<_>>();
    drop(gather);

    // Write back through disjoint component and slot borrows while the skin
    // matrices are hot. Join every task before notifying the render world.
    let changes = jobs.par_chunk_map_mut(ComputeTaskPool::get(), *batch, |_, chunk| {
        let mut worker = locals.borrow_local_mut_or(|| Worker::new(settings, pool.as_ref()));
        let mut dirty = false;
        for job in chunk {
            let (actor, destination) = job.take().unwrap();
            dirty |= frame.evaluate(&mut worker, actor, destination);
        }
        dirty
    });
    let _commit = profile::COMMIT.start();
    drop(jobs);
    drop(rows);
    if changes.into_iter().any(std::convert::identity) {
        let _ = buffer.unwrap().0.into_inner();
    }
    publish(locals, pool);
    finish(
        locals,
        pending,
        &mut finished,
        query.iter().map(|((((entity, ..), ..), _), _)| entity),
    );
}
