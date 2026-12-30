//! Test-only staging trial. Production schedules `poses::upload`.
use super::*;
use crate::animation::profile;
use bevy::tasks::{ComputeTaskPool, ParallelSliceMut};

// Borrow each live row at most once, even when ECS order differs from slot order.
// Holes are legal and never need clearing. Only the caller marks the asset dirty.
pub(crate) fn destination<'a>(
    rows: &mut [Option<&'a mut Pose>],
    slot: &Ref<PoseSlot>,
    initialized: usize,
) -> (&'a mut Pose, bool) {
    let index = usize::from(slot.0);
    (
        rows[index].take().expect("duplicate pose lease"),
        index >= initialized || slot.is_changed(),
    )
}

pub(crate) fn prepare<'a>(
    table: &PoseTable,
    buffers: &'a mut Assets<ShaderBuffer>,
) -> (bevy::asset::AssetMut<'a, ShaderBuffer>, usize) {
    table
        .prepare(buffers)
        .expect("trial requires a populated pose table")
}

// Map changed slot leases to entities once. Vacant rows keep their old bytes.
// Querying by generation and checking the lease makes stale entries harmless.
pub(crate) fn upload_ranges(
    In(chunk): In<usize>,
    table: Res<PoseTable>,
    settings: Res<VoxelRenderSettings>,
    mut owners: Local<Vec<Option<Entity>>>,
    leases: Query<(Entity, &PoseSlot), Changed<PoseSlot>>,
    characters: Query<(&PoseSlot, &SkeletonData)>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let _timer = profile::UPLOAD.start();
    owners.resize(table.next as usize, None);
    for (entity, slot) in &leases {
        owners[usize::from(slot.0)] = Some(entity);
    }
    let Some((mut buffer, _)) = table.prepare(&mut buffers) else {
        return;
    };

    // Only the main thread owns AssetMut. Workers borrow disjoint slices
    // and report actual changes so a paused table emits no modification.
    let Some(mut rows) = buffer.bypass_change_detection().cast_slice_mut::<Pose>() else {
        return;
    };
    let owners = owners.as_slice();
    let bypass = settings.bypass_skinning;
    let fill = |part: usize, rows: &mut [Pose]| {
        let start = part * chunk;
        let mut dirty = false;
        for (offset, row) in rows.iter_mut().enumerate() {
            let index = start + offset;
            let Some((slot, skeleton)) = owners[index].and_then(|e| characters.get(e).ok()) else {
                continue;
            };
            if usize::from(slot.0) != index {
                continue;
            }
            let source = if bypass {
                &[Mat4::IDENTITY; MAX_BONES]
            } else {
                &skeleton.skin_matrices
            };
            profile::COMPARES.record();
            if row != source {
                profile::WRITES.record();
                *row = *source;
                dirty = true;
            }
        }
        dirty
    };

    // A zero chunk runs the same lookup serially to isolate scheduling cost.
    let changed = if chunk == 0 {
        fill(0, rows)
    } else {
        rows.par_chunk_map_mut(ComputeTaskPool::get(), chunk, fill)
            .into_iter()
            .any(std::convert::identity)
    };
    if changed {
        // Mark the asset once after all writes. Growth is already tracked.
        let _ = buffer.into_inner();
    }
}

#[test]
fn ranges_preserve_holes_recycled_slots_and_unchanged_assets() {
    check_slots(false);
}

#[test]
fn fused_batches_preserve_holes_recycled_slots_and_unchanged_assets() {
    check_slots(true);
}

fn check_slots(fused: bool) {
    use crate::{
        animation::parallel::{Workers, contiguous},
        prelude::*,
    };
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<ShaderBuffer>()
        .init_resource::<PoseTable>()
        .init_resource::<VoxelRenderSettings>();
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
            app.world_mut()
                .run_system_cached_with(upload_ranges, chunk)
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
        let handle = world.resource::<PoseTable>().buffer.as_ref().unwrap();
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
