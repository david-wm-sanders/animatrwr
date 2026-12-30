mod sweep;
use super::*;
use crate::{components::SkeletonData, plugin_tests};
use bevy::{
    camera::{ComputedCameraValues, RenderTarget, RenderTargetInfo},
    time::TimeUpdateStrategy,
};
use std::time::Duration;

fn camera(app: &mut App, transform: Transform) -> Entity {
    let size = UVec2::new(1920, 1080);
    let mut projection = Projection::Perspective(PerspectiveProjection {
        far: 7735.,
        ..default()
    });
    projection.update(1920., 1080.);
    app.world_mut()
        .spawn((
            Camera3d::default(),
            Camera {
                computed: ComputedCameraValues {
                    clip_from_view: projection.get_clip_from_view(),
                    target_info: Some(RenderTargetInfo {
                        physical_size: size,
                        ..default()
                    }),
                    ..default()
                },
                ..default()
            },
            RenderTarget::None { size },
            projection,
            transform,
        ))
        .id()
}

fn actor() -> (App, Entity, Entity) {
    actor_in(plugin_tests::full_host())
}

fn actor_in(mut app: App) -> (App, Entity, Entity) {
    app.add_plugins(TransformPlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            125,
        )));
    let cam = camera(&mut app, Transform::from_xyz(100., 2., 10.));
    let root = plugin_tests::spawn_paused_arm(app.world_mut());
    app.world_mut()
        .entity_mut(root)
        .insert(PoseEvaluationPolicy::WhenVisible);
    app.update();
    app.update();
    app.world_mut()
        .get_mut::<AnimationPlayer>(root)
        .unwrap()
        .playing = true;
    app.update();
    assert!(pending(&app, root));
    (app, cam, root)
}

fn pending(app: &App, root: Entity) -> bool {
    app.world().get::<PoseState>(root).unwrap().pending
}

#[test]
fn parallel_request_respects_current_visibility_and_resamples_on_reentry() {
    let mut app = App::new();
    app.insert_resource(crate::VoxelPlaybackExecution::Parallel);
    let (mut app, camera, root) = actor_in(plugin_tests::full_host_with(app));
    let held = app
        .world()
        .get::<SkeletonData>(root)
        .unwrap()
        .particle_positions
        .clone();
    app.update();
    assert!(pending(&app, root));
    assert_eq!(
        app.world()
            .get::<SkeletonData>(root)
            .unwrap()
            .particle_positions,
        held
    );
    app.world_mut()
        .entity_mut(camera)
        .insert(Transform::from_xyz(0., 2., 10.));
    app.update();
    assert!(!pending(&app, root));
    assert_ne!(
        app.world()
            .get::<SkeletonData>(root)
            .unwrap()
            .particle_positions,
        held
    );
}

#[test]
fn worker_selection_fills_a_cold_clip_before_advancing_its_clock() {
    let (mut app, cam, root) = actor();
    let mut cache = app.world_mut().resource_mut::<ClipBounds>();
    cache.worker_batch = Some(16);
    cache.radii.clear();
    app.update();
    assert!(pending(&app, root));
    assert_eq!(app.world().resource::<ClipBounds>().radii.len(), 1);
    app.world_mut()
        .entity_mut(cam)
        .insert(Transform::from_xyz(0., 2., 10.));
    app.update();
    assert!(!pending(&app, root));
}

#[test]
fn outline_padding_admits_a_point_outside_the_unexpanded_view() {
    use bevy::{camera::visibility::RenderLayers, ecs::system::SystemState, math::Affine3A};

    let mut app = plugin_tests::full_host();
    let cam = camera(&mut app, Transform::IDENTITY);
    let clip = app.world().get::<Camera>(cam).unwrap().clip_from_view();
    let mut state = SystemState::<views::Cameras>::new(app.world_mut());
    let cameras = state.get(app.world()).unwrap();
    // Isolate the four-pixel exterior plus one sample guard from hysteresis.
    let views = cameras.current([0.; 2]);
    let admitted = |pixels: f32| {
        let x = 100. * (1. + pixels / 960.) / clip.x_axis.x;
        let sphere =
            views::Sphere::new(Affine3A::IDENTITY, Vec3::new(x, 0., -100.), 0., 0., 0.).unwrap();
        views::outside(&views, &RenderLayers::default(), sphere, true).is_none()
    };
    assert!(admitted(4.));
    assert!(!admitted(6.));
}

#[test]
fn current_transforms_projection_and_parenting_override_last_frame() {
    let (mut app, cam, root) = actor();
    let at = |x| Transform::from_xyz(x, 2., 10.);
    app.world_mut().entity_mut(cam).insert(at(0.));
    app.update();
    assert!(!pending(&app, root));
    let pose = app.world().get::<SkeletonData>(root).unwrap();
    assert_eq!(pose.particle_positions[2], Vec3::new(0.25, 3.75, 0.));
    app.world_mut()
        .entity_mut(root)
        .insert(Transform::from_xyz(100., 0., 0.));
    app.update();
    assert!(pending(&app, root));
    app.world_mut().entity_mut(cam).insert(at(100.));
    app.update();
    assert!(!pending(&app, root));
    app.world_mut().entity_mut(cam).insert(at(0.));
    app.update();
    assert!(pending(&app, root));
    // Projection changed before Bevy has refreshed the computed matrix.
    app.world_mut()
        .entity_mut(cam)
        .insert(Projection::Perspective(PerspectiveProjection {
            fov: 3.1,
            ..default()
        }));
    app.update();
    assert!(!pending(&app, root));
    app.world_mut().despawn(cam);
    let other = camera(&mut app, at(0.));
    app.update();
    assert!(pending(&app, root));
    let parent = app
        .world_mut()
        .spawn(Transform::from_xyz(100., 0., 0.))
        .id();
    app.world_mut().entity_mut(other).insert(ChildOf(parent));
    app.update();
    assert!(!pending(&app, root));
}

#[test]
fn active_views_match_draw_layers_and_include_nearby_behind_the_camera() {
    let (mut app, _, root) = actor();
    let second = camera(&mut app, Transform::from_xyz(0., 2., 10.));
    app.update();
    assert!(!pending(&app, root));
    app.world_mut()
        .entity_mut(second)
        .insert(RenderLayers::layer(2));
    app.update();
    assert!(pending(&app, root));
    let child = app.world().get::<Children>(root).unwrap()[0];
    app.world_mut()
        .entity_mut(child)
        .insert(RenderLayers::layer(0).with(2));
    app.update();
    assert!(!pending(&app, root));
    app.world_mut().get_mut::<Camera>(second).unwrap().is_active = false;
    app.update();
    assert!(pending(&app, root));
    app.world_mut().get_mut::<Camera>(second).unwrap().is_active = true;
    app.world_mut()
        .entity_mut(second)
        .insert(Transform::from_xyz(0., 2., -20.));
    app.update();
    assert!(pending(&app, root));
    app.world_mut()
        .entity_mut(root)
        .insert(PoseEvaluationPolicy::WhenVisibleOrNearby { radius: 25. });
    app.update();
    app.update();
    assert!(!pending(&app, root));
}

#[test]
fn clip_edits_blends_scale_and_billboard_reach_prevent_rejection() {
    let (mut app, _, root) = actor();
    let id = app.world().get::<AnimationSet>(root).unwrap().0.id();
    let mut assets = app
        .world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>();
    let mut library = assets.get_mut(id).unwrap();
    for joint in &mut library.clips[0].keyframes[1].positions {
        joint.x += 110.;
    }
    drop(library);
    for _ in 0..4 {
        app.update();
    }
    assert!(!pending(&app, root));
    let world = app.world_mut();
    let mut actors = world.query::<(&mut AnimationPlayer, &mut ClipTransition)>();
    let (mut player, mut transition) = actors.get_mut(world, root).unwrap();
    player.play_clip(&mut transition, "once", 0.5);
    player.speed = 1.;
    app.update();
    assert!(!pending(&app, root));
    assert_eq!(app.world().resource::<ClipBounds>().radii.len(), 2);
    for _ in 0..4 {
        app.update();
    }
    assert!(pending(&app, root));
    app.world_mut()
        .entity_mut(root)
        .insert(Transform::from_scale(Vec3::new(80., 1., 1.)));
    app.update();
    assert!(!pending(&app, root));
    app.world_mut().entity_mut(root).insert(Transform::IDENTITY);
    let child = app.world().get::<Children>(root).unwrap()[0];
    app.world_mut()
        .get_mut::<SkinnedUniforms>(child)
        .unwrap()
        .outline_offset = 100.;
    app.update();
    assert!(!pending(&app, root));
    app.world_mut()
        .get_mut::<SkinnedUniforms>(child)
        .unwrap()
        .outline_offset = 0.;
    app.update();
    assert!(pending(&app, root));
}

#[test]
fn bound_encloses_bind_and_interpolated_voxels() {
    let model = plugin_tests::arm();
    let clips = plugin_tests::clips();
    let clip = &clips.clips[0];
    let radius = clip_radius(&model, clip).unwrap();
    let mut pose = SkeletonData::default();
    for step in 0..=32_u16 {
        crate::sample_paused_pose(&mut pose, &model, clip, f32::from(step) / 16.);
        for point in &model.points {
            let p = point.position.as_vec3();
            let skin = pose.skin_matrices[point.bone_index as usize];
            assert!(p.distance(model.rest_pose_center) <= radius);
            assert!(skin.transform_point3(p).distance(model.rest_pose_center) <= radius + 0.001);
        }
    }
}
