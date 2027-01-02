//! Stage pose rows at the upload boundary so edits made after playback are included.
//! Each parallel job owns a disjoint range of the shared CPU-side buffer.
use super::{
    MAX_BONES, Pose, PoseSlot, PoseTable, ShaderBuffer, SkeletonData, VoxelRenderSettings,
};
#[cfg(test)]
use crate::animation::profile;
use bevy::prelude::*;
use bevy::tasks::{ComputeTaskPool, ParallelSliceMut};

/// Each bit in a dirty mask represents one pose row.
pub(crate) const STAGING_ROWS: usize = u64::BITS as usize;

// Borrow each live row at most once, even when ECS order differs from slot order.
// Holes are legal and never need clearing. Only the caller marks the asset dirty.
#[cfg(test)]
pub(crate) fn destination<'a>(
    rows: &mut [Option<&'a mut Pose>],
    slot: &Ref<PoseSlot>,
    initialized: usize,
) -> (&'a mut Pose, bool) {
    let index = usize::from(slot.index());
    (
        rows[index].take().expect("duplicate pose lease"),
        index >= initialized || slot.is_changed(),
    )
}

#[cfg(test)]
pub(crate) fn prepare<'a>(
    table: &PoseTable,
    buffers: &'a mut Assets<ShaderBuffer>,
) -> (bevy::asset::AssetMut<'a, ShaderBuffer>, usize) {
    table
        .prepare(buffers)
        .expect("trial requires a populated pose table")
}

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    Mask,
    #[cfg(test)]
    Guard,
    #[cfg(test)]
    Unfiltered,
}

#[derive(Default)]
struct History {
    owners: Vec<Option<Entity>>,
    masks: Vec<u64>,
    previous: Option<(Filter, bool)>,
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Staging<'w, 's> {
    table: Res<'w, PoseTable>,
    settings: Res<'w, VoxelRenderSettings>,
    history: Local<'s, History>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
    leases: Query<'w, 's, (Entity, &'static PoseSlot), Changed<PoseSlot>>,
    edits: Query<'w, 's, &'static PoseSlot, Changed<SkeletonData>>,
    characters: Query<'w, 's, (&'static PoseSlot, &'static SkeletonData)>,
}

#[cfg(all(feature = "parallel-playback", not(target_arch = "wasm32")))]
pub(crate) fn upload(staging: Staging) {
    stage(staging, Filter::Mask, STAGING_ROWS, true);
}

// Preserve the dense guard and adjustable batches for the measurement controls.
#[cfg(test)]
pub(crate) fn upload_ranges(
    In(chunk): In<usize>,
    staging: Staging,
    filter: Option<Res<Filter>>,
    demand: Option<Res<crate::animation::parallel::Demand>>,
) {
    stage(
        staging,
        filter.as_deref().copied().unwrap_or(Filter::Unfiltered),
        chunk,
        demand.is_none_or(|d| d.parallel),
    );
}

fn mark(masks: &mut [u64], slot: PoseSlot) {
    let index = usize::from(slot.index());
    masks[index / STAGING_ROWS] |= 1 << (index % STAGING_ROWS);
}

fn stage(staging: Staging, filter: Filter, chunk: usize, parallel: bool) {
    #[cfg(test)]
    let _timer = profile::UPLOAD.start();
    let Staging {
        table,
        settings,
        mut history,
        mut buffers,
        leases,
        edits,
        characters,
    } = staging;
    let count = table.len();
    let History {
        owners,
        masks,
        previous,
    } = &mut *history;
    // A slot can be recycled even when the new owner's pose is unchanged.
    owners.resize(count, None);
    if filter == Filter::Mask {
        masks.clear();
        masks.resize(count.div_ceil(STAGING_ROWS), 0);
    }
    #[cfg(test)]
    let mut leased = false;
    for (entity, slot) in &leases {
        #[cfg(test)]
        {
            leased = true;
        }
        owners[usize::from(slot.index())] = Some(entity);
        if filter == Filter::Mask {
            mark(masks, *slot);
        }
    }
    let Some((mut buffer, initialized)) = table.prepare(&mut buffers) else {
        *previous = None;
        return;
    };

    let bypass = settings.bypass_skinning;
    let refresh = previous.replace((filter, bypass)) != Some((filter, bypass))
        || table.is_added()
        || initialized < count;
    let masked = !refresh && filter == Filter::Mask;
    if masked {
        // At most 8 KiB of masks even for a full 65,536-slot table.
        if !bypass {
            for slot in &edits {
                mark(masks, *slot);
            }
        }
        if masks.iter().all(|&bits| bits == 0) {
            return;
        }
    }
    #[cfg(test)]
    if !refresh && filter == Filter::Guard && !leased && (bypass || edits.is_empty()) {
        return;
    }

    // AssetMut stays on this thread. Only mark it after all jobs have joined,
    // and only when the destination matrix bytes actually changed.
    let Some(rows) = buffer.bypass_change_detection().cast_slice_mut::<Pose>() else {
        *previous = None;
        return;
    };
    let rows = &mut rows[..count];
    let owners = owners.as_slice();
    let write = |index: usize, row: &mut Pose| {
        let Some((slot, skeleton)) = owners[index].and_then(|e| characters.get(e).ok()) else {
            return false;
        };
        if usize::from(slot.index()) != index {
            return false;
        }
        let source = if bypass {
            &[Mat4::IDENTITY; MAX_BONES]
        } else {
            &skeleton.skin_matrices
        };
        #[cfg(test)]
        profile::COMPARES.record();
        if row == source {
            return false;
        }
        #[cfg(test)]
        profile::WRITES.record();
        *row = *source;
        true
    };
    let changed = if masked {
        stage_masked(rows, masks, parallel, write)
    } else {
        stage_dense(rows, chunk, write)
    };
    if changed {
        let _ = buffer.into_inner();
    }
}

// Table growth, recreation and bypass changes can affect every live row.
fn stage_dense(
    mut rows: &mut [Pose],
    chunk: usize,
    write: impl Fn(usize, &mut Pose) -> bool + Sync,
) -> bool {
    let fill = |part: usize, rows: &mut [Pose]| {
        let mut dirty = false;
        for (offset, row) in rows.iter_mut().enumerate() {
            dirty |= write(part * chunk + offset, row);
        }
        dirty
    };
    #[cfg(test)]
    if chunk == 0 {
        return fill(0, rows);
    }
    rows.par_chunk_map_mut(ComputeTaskPool::get(), chunk, fill)
        .into_iter()
        .any(std::convert::identity)
}

fn stage_masked(
    rows: &mut [Pose],
    masks: &[u64],
    parallel: bool,
    write: impl Fn(usize, &mut Pose) -> bool + Sync,
) -> bool {
    let fill = |(part, (batch, mut bits)): (usize, (&mut [Pose], u64))| {
        let mut dirty = false;
        while bits != 0 {
            let offset = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            dirty |= write(part * STAGING_ROWS + offset, &mut batch[offset]);
        }
        dirty
    };
    let jobs = rows
        .chunks_mut(STAGING_ROWS)
        .zip(masks.iter().copied())
        .enumerate()
        .filter(|(_, (_, bits))| *bits != 0);
    if !parallel {
        // Complete every write, even after the first change.
        let mut dirty = false;
        for job in jobs {
            dirty |= fill(job);
        }
        return dirty;
    }
    let fill = &fill;
    ComputeTaskPool::get()
        .scope(|scope| {
            for job in jobs {
                scope.spawn(async move { fill(job) });
            }
        })
        .into_iter()
        .any(std::convert::identity)
}

#[test]
fn ranges_preserve_holes_recycled_slots_and_unchanged_assets() {
    check_slots(false, None);
}

#[test]
fn filtered_staging_preserves_holes_recycled_slots_and_unchanged_assets() {
    for mode in [Filter::Guard, Filter::Mask] {
        check_slots(false, Some(mode));
    }
}

#[test]
fn fused_batches_preserve_holes_recycled_slots_and_unchanged_assets() {
    check_slots(true, None);
}

#[cfg(test)]
fn check_slots(fused: bool, filter: Option<Filter>) {
    use crate::{
        animation::parallel::{Workers, contiguous},
        prelude::*,
    };
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<ShaderBuffer>()
        .init_resource::<PoseTable>()
        .init_resource::<VoxelRenderSettings>();
    if let Some(mode) = filter {
        app.insert_resource(mode);
    }
    if fused {
        app.init_resource::<Assets<VoxelModelAsset>>()
            .init_resource::<Assets<VoxelAnimationAsset>>()
            .add_message::<AnimationFinished>()
            .init_resource::<Workers>()
            .insert_resource(contiguous::Contiguous::Fused);
    }
    let spawn = |world: &mut World, x: f32| {
        let slot = world.resource_scope(|world, mut table: Mut<PoseTable>| {
            table
                .allocate(&mut world.resource_mut::<Assets<ShaderBuffer>>())
                .unwrap()
                .0
        });
        let mut skeleton = SkeletonData::default();
        skeleton.skin_matrices[0] = Mat4::from_translation(Vec3::X * x);
        let mut root = world.spawn((slot, skeleton));
        if fused {
            // Pending assets leave the known matrices intact.
            root.insert((
                VoxelModelRef(default()),
                AnimationSet(default()),
                ClipTransition::default(),
                AnimationPlayer {
                    clip_name: "pending".into(),
                    time: 0.,
                    playing: false,
                    speed: 1.,
                },
            ));
        }
        root.id()
    };
    let check = |app: &mut App, chunk: usize, expected: &[f32], modified: bool| {
        if fused {
            app.world_mut().resource_mut::<Workers>().batch = chunk.max(1);
            app.world_mut()
                .run_system_cached(contiguous::animate)
                .unwrap();
        } else {
            let rows = filter.map_or(chunk, |_| STAGING_ROWS);
            app.world_mut()
                .run_system_cached_with(upload_ranges, rows)
                .unwrap();
        }
        app.update();
        let world = app.world_mut();
        let count = world
            .resource_mut::<Messages<AssetEvent<ShaderBuffer>>>()
            .drain()
            .filter(|event| matches!(event, AssetEvent::Modified { .. }))
            .count();
        assert_eq!(count, usize::from(modified));
        let handle = world.resource::<PoseTable>().buffer().unwrap();
        let rows = world
            .resource::<Assets<ShaderBuffer>>()
            .get(handle)
            .unwrap()
            .cast_slice::<Pose>()
            .unwrap();
        assert_eq!(rows.len(), expected.len());
        for (row, &x) in rows.iter().zip(expected) {
            assert_eq!(row[0], Mat4::from_translation(Vec3::X * x));
        }
    };

    let a = spawn(app.world_mut(), 1.);
    let b = spawn(app.world_mut(), 2.);
    let c = spawn(app.world_mut(), 3.);
    check(&mut app, 2, &[1., 2., 3.], true);
    check(&mut app, 2, &[1., 2., 3.], false);
    app.world_mut().despawn(b);
    check(&mut app, 1, &[1., 2., 3.], false);
    let d = spawn(app.world_mut(), 4.);
    check(&mut app, 2, &[1., 4., 3.], true);
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bypass_skinning = true;
    check(&mut app, 1, &[0., 0., 0.], true);
    check(&mut app, 2, &[0., 0., 0.], false);
    app.world_mut()
        .resource_mut::<VoxelRenderSettings>()
        .bypass_skinning = false;
    check(&mut app, 0, &[1., 4., 3.], true);
    for entity in [a, c, d] {
        app.world_mut().despawn(entity);
    }
    spawn(app.world_mut(), 5.);
    check(&mut app, 2, &[5.], true);
}

#[test]
fn filtered_staging_catches_late_edits_reassignment_and_recreated_buffers() {
    use crate::VoxelAnimSet;
    ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    for filter in [Filter::Guard, Filter::Mask] {
        let mut app = App::new();
        let mut table = PoseTable::default();
        let mut buffers = Assets::<ShaderBuffer>::default();
        let mut roots = Vec::new();
        for _ in 0..130 {
            let (slot, _) = table.allocate(&mut buffers).unwrap();
            roots.push(app.world_mut().spawn((slot, SkeletonData::default())).id());
        }
        let handle = table.buffer().cloned().unwrap();
        app.insert_resource(table)
            .insert_resource(buffers)
            .insert_resource(filter)
            .init_resource::<VoxelRenderSettings>()
            .configure_sets(
                Update,
                (VoxelAnimSet::Animate, VoxelAnimSet::UploadMaterials).chain(),
            )
            .add_systems(
                Update,
                (|| STAGING_ROWS)
                    .pipe(upload_ranges)
                    .in_set(VoxelAnimSet::UploadMaterials),
            );
        app.update();
        // A host can still change the last row of one chunk and the first of
        // another after animation. Include the tail of an incomplete chunk.
        let targets = [roots[63], roots[64], roots[129]];
        app.add_systems(
            Update,
            (move |mut actors: Query<&mut SkeletonData>| {
                for entity in targets {
                    actors.get_mut(entity).unwrap().skin_matrices[0] =
                        Mat4::from_translation(Vec3::X);
                }
            })
            .after(VoxelAnimSet::Animate)
            .before(VoxelAnimSet::UploadMaterials)
            .run_if(run_once),
        );
        let check = |app: &mut App, changed: &[usize]| {
            app.update();
            let rows = app
                .world()
                .resource::<Assets<ShaderBuffer>>()
                .get(&handle)
                .unwrap()
                .cast_slice::<Pose>()
                .unwrap();
            assert_eq!(rows.len(), 130);
            for (i, row) in rows.iter().enumerate() {
                let x = if changed.contains(&i) { 1. } else { 0. };
                assert_eq!(row[0], Mat4::from_translation(Vec3::X * x));
            }
        };
        check(&mut app, &[63, 64, 129]);
        app.world_mut()
            .resource_mut::<Assets<ShaderBuffer>>()
            .insert(handle.id(), ShaderBuffer::from(Vec::<Pose>::new()))
            .unwrap();
        check(&mut app, &[63, 64, 129]);
        app.world_mut().despawn(roots[64]);
        let replacement = app
            .world_mut()
            .resource_scope(|world, mut table: Mut<PoseTable>| {
                table
                    .allocate(&mut world.resource_mut::<Assets<ShaderBuffer>>())
                    .unwrap()
                    .0
            });
        assert_eq!(replacement.index(), 64);
        app.world_mut().entity_mut(roots[3]).insert(replacement);
        check(&mut app, &[63, 129]);
    }
}
