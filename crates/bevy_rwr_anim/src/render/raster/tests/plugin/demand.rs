//! Untimed integrated Ultra prefix measurements. The final header belongs
//! to the shared bin, even when no projected square covers more than 64 tiles.
use super::{VoxelPath, activate, lifetime, running_cowboy, spawn_actor};
use crate::{
    VoxelCameraFade, VoxelCameraFadeRange, VoxelRasterBudget,
    components::{AnimationPlayer, PendingVoxelCharacter},
    point_pool::tests::read_range_on,
    render::{
        raster::{Views, capacity::Policy, pipelines::Slot},
        test_support::camera::{Shot, render_id},
    },
};
use bevy::{
    prelude::*,
    render::{
        RenderApp,
        render_resource::{Buffer, BufferDescriptor, BufferUsages},
        renderer::{RenderDevice, RenderQueue},
    },
};
use gpu_benchmark::supervision;

fn measure(app: &App, camera: Entity, case: &str, frame: u16) -> (u64, u32, Option<blake3::Hash>) {
    let world = app.sub_app(RenderApp).world();
    let layers = world
        .resource::<Views>()
        .active(render_id(app, camera))
        .unwrap();
    let [pass] = layers.passes.as_slice() else {
        panic!("expected one pass")
    };
    assert_eq!(layers.partial, usize::from(case == "fade"));
    let layout = pass.reservation.layout;
    assert_eq!(
        pass.composed.load(std::sync::atomic::Ordering::Relaxed),
        layout.actors
    );
    let tail = |slot, size| {
        let buffer = &pass.buffers[&slot];
        read_range_on(
            world.resource::<RenderDevice>(),
            world.resource::<RenderQueue>(),
            buffer,
            buffer.size() - size,
            size,
        )
    };
    assert_eq!(tail(Slot::Status, 4), [0; 4]);
    let base: u32 = bytemuck::pod_read_unaligned(&tail(Slot::Sums, 4));
    let [local, shared]: [u32; 2] = bytemuck::pod_read_unaligned(&tail(Slot::Headers, 8));
    let total = u64::from(base) + u64::from(local) + u64::from(shared);
    let reserved = pass.buffers[&Slot::Ids].size() / 4;
    assert!(total > 0 && total <= reserved);
    let baseline = reserved == u64::from(layout.points) * 64;
    if baseline || pass.feedback.is_some() {
        eprintln!(
            "demand,{case},{frame},{},{},{total},{shared},{reserved}",
            layout.actors, layout.points
        );
    }
    let hash = (matches!(case, "full" | "partial") && matches!(frame, 0 | 25 | 47)).then(|| {
        let mut hash = blake3::Hasher::new();
        let output = &pass.buffers[&Slot::Output];
        let mut offset = 0;
        while offset < output.size() {
            let size = (output.size() - offset).min(32 << 20);
            hash.update(&read_range_on(
                world.resource::<RenderDevice>(),
                world.resource::<RenderQueue>(),
                output,
                offset,
                size,
            ));
            offset += size;
        }
        hash.finalize()
    });
    (total, shared, hash)
}

// Keep the fixed buffer alive and charged. Replay a frozen grid frame
// with a smaller binding and restore before the next camera admission.
// This is a single-view experiment, never a source of live capacity hints.
fn exchange(app: &mut App, camera: Entity, buffer: &mut Buffer) {
    let id = render_id(app, camera);
    let mut views = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>();
    let [pass] = views.states.get_mut(&id).unwrap().passes.as_mut_slice() else {
        panic!("expected one grid pass")
    };
    std::mem::swap(pass.buffers.get_mut(&Slot::Ids).unwrap(), buffer);
}

fn grid_sample(app: &mut App, camera: Entity, case: &str, frame: u16, buffer: &mut Buffer) {
    app.update();
    let expected = measure(app, camera, case, frame);
    assert!(expected.0 <= buffer.size() / 4);
    let id = buffer.id();
    exchange(app, camera, buffer);
    app.update();
    assert_eq!(measure(app, camera, case, frame), expected);
    exchange(app, camera, buffer);
    assert_eq!(id, buffer.id());
    if let Some(hash) = expected.2 {
        eprintln!("reuse,{case},{frame},{},{hash}", buffer.size());
    }
}

pub(super) fn host() -> (App, Entity) {
    host_with_playback(default())
}

pub(super) fn host_with_playback(execution: crate::VoxelPlaybackExecution) -> (App, Entity) {
    // The compute fallback also installs extraction of private fade requests.
    let mut app = lifetime::host_with_playback(VoxelPath::ComputeDirect, execution);
    // Historical comparisons start with fixed capacity until recovery::force.
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Views>()
        .capacity_override = Some(Policy::Fixed);
    app.insert_resource(VoxelRasterBudget(2 << 30));
    supervision::admit(&mut app, "camera").unwrap();
    let camera = Shot::new(&mut app).cam;
    (app, camera)
}

fn pose(app: &mut App, actors: &[Entity], time: f32) {
    for &id in actors {
        app.world_mut().get_mut::<AnimationPlayer>(id).unwrap().time = time;
    }
}

pub(super) fn models() -> impl Iterator<Item = bevy_rwr_assets::VoxelModelAsset> {
    let root = std::path::PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
        .join("media/packages/vanilla/models");
    let mut paths: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|s| s == "xml") && !p.ends_with("soldier_invisible.xml")
        })
        .collect();
    paths.sort();
    paths.into_iter().filter_map(|path| {
        let xml = std::fs::read_to_string(path).unwrap();
        xml.contains("<stick")
            .then(|| bevy_rwr_assets::parse_voxel_model(&xml).unwrap())
    })
}

pub(super) fn roster(app: &mut App, clip: &bevy_rwr_assets::AnimationClip) -> (Vec<Entity>, usize) {
    let mut actors = vec![];
    let mut points = 0;
    for model in models() {
        points += model.points.len();
        let i = u16::try_from(actors.len()).unwrap();
        let actor = spawn_actor(app, model, clip.clone(), 0.35);
        app.world_mut().flush();
        // Match the viewer's 17-column grid and uncentred model origins.
        let position = Vec3::new(f32::from(i % 17) - 8., 0., f32::from(i / 17) - 8.);
        app.world_mut()
            .get_mut::<PendingVoxelCharacter>(actor)
            .unwrap()
            .transform = Transform::from_translation(position * 65.);
        actors.push(actor);
    }
    assert_eq!((actors.len(), points), (274, 577_013));
    (actors, points)
}

pub(super) fn grid_camera(app: &mut App, camera: Entity, scale: f32) {
    let target = Vec3::Y * 27.5;
    let offset = Vec3::new(0.65, 0.8, 0.65) * (1933.75 * scale);
    app.world_mut().entity_mut(camera).insert((
        Transform::from_translation(target + offset).looking_at(target, Vec3::Y),
        Projection::Perspective(PerspectiveProjection {
            far: 7735.,
            ..default()
        }),
    ));
}

#[test]
#[ignore = "Supervised installed vanilla 274-model LAB BENCH reference"]
fn grid() {
    grid_sweep(false);
}

#[test]
#[ignore = "Supervised adaptive replay of the 9.7B grid trace"]
fn adaptive_grid() {
    grid_sweep(true);
}

fn grid_sweep(adaptive: bool) {
    let (mut app, camera) = host();
    let (_, clip) = running_cowboy();
    let (actors, points) = roster(&mut app, &clip);
    let mut pool = if adaptive {
        super::recovery::force(&mut app, None);
        None
    } else {
        let size = u64::try_from(points).unwrap() * 3 * 4;
        app.insert_resource(VoxelRasterBudget((2 << 30) - size));
        let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
        let limits = device.limits();
        assert!(
            size <= limits
                .max_buffer_size
                .min(limits.max_storage_buffer_binding_size)
        );
        Some(device.create_buffer(&BufferDescriptor {
            label: Some("9.7B reusable grid IDs"),
            size,
            usage: BufferUsages::STORAGE,
            mapped_at_creation: false,
        }))
    };
    let mut previous = None;
    for (case, scale) in [("full", 1.), ("partial", 0.3)] {
        supervision::admit(&mut app, case).unwrap();
        grid_camera(&mut app, camera, scale);
        activate(&mut app, camera);
        pose(&mut app, &actors, 0.35);
        for frame in 0..48 {
            if frame >= 4 {
                pose(
                    &mut app,
                    &actors,
                    clip.end_time * f32::from(frame - 4) / 44.,
                );
            }
            if let Some(pool) = &mut pool {
                grid_sample(&mut app, camera, case, frame, pool);
            } else {
                app.update();
                let (_, _, hash) = measure(&app, camera, case, frame);
                let views = app.sub_app(RenderApp).world().resource::<Views>();
                let ids =
                    &views.active(render_id(&app, camera)).unwrap().passes[0].buffers[&Slot::Ids];
                if previous.replace(ids.id()).is_some_and(|id| id != ids.id()) {
                    eprintln!("resize,{case},{frame},{}", ids.size());
                }
                if let Some(hash) = hash {
                    eprintln!("reuse,{case},{frame},{},{hash}", ids.size());
                }
            }
        }
    }
    lifetime::settled(&mut app, 1);
}

#[test]
#[ignore = "Supervised zoom and private fade with the installed running cowboy"]
fn zoom() {
    zoom_sweep(false);
}

#[test]
#[ignore = "Supervised adaptive replay of the 9.7B zoom and fade trace"]
fn adaptive_zoom() {
    zoom_sweep(true);
}

fn zoom_sweep(adaptive: bool) {
    let (mut app, camera) = host();
    if adaptive {
        super::recovery::force(&mut app, None);
    }
    let (model, clip) = running_cowboy();
    // The fade measures distance from the skeleton capsule. The hat and
    // other off-centre voxels shift the ordinary rest-pose bounding box.
    let joints = &model.rest_particle_positions;
    let lo = joints.iter().copied().reduce(Vec3::min).unwrap();
    let hi = joints.iter().copied().reduce(Vec3::max).unwrap();
    let actor = spawn_actor(&mut app, model, clip.clone(), 0.35);
    app.world_mut().flush();
    app.world_mut()
        .get_mut::<PendingVoxelCharacter>(actor)
        .unwrap()
        .transform
        .translation = -lo.midpoint(hi);
    activate(&mut app, camera);
    for case in ["zoom", "fade"] {
        supervision::admit(&mut app, case).unwrap();
        if case == "fade" {
            app.world_mut().entity_mut(camera).insert((
                VoxelCameraFade,
                VoxelCameraFadeRange::new(15., 30.).unwrap(),
            ));
            activate(&mut app, camera);
        }
        for frame in 0..64 {
            let t = f32::from(frame) / 63.;
            let distance = if case == "zoom" {
                320. * 0.05_f32.powf(t)
            } else {
                29. - 13. * t
            };
            app.world_mut()
                .get_mut::<Transform>(camera)
                .unwrap()
                .translation = Vec3::Z * distance;
            pose(&mut app, &[actor], clip.end_time * t);
            app.update();
            measure(&app, camera, case, frame);
        }
    }
    lifetime::settled(&mut app, 1);
}
