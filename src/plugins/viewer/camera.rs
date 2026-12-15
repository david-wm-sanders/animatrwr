//! Orbit and free-camera controls share one scene camera.
use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraState};
use bevy::camera_controller::pan_orbit_camera::controller::component::Sensitivity;
use bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;
use bevy::camera_controller::{
    free_camera::FreeCameraPlugin, pan_orbit_camera::controller::MinimalPanOrbitCameraPlugin,
};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;

use super::{
    ViewerMode,
    catalog::{DemoCharacter, ViewerSelection},
    stress_test,
};
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::{VoxelAnimSet, components::VoxelModelRef};
use rwr_catalog::integration::LoadedCatalog;

pub(super) struct ViewerCameraPlugin;

const INITIAL_TARGET: Vec3 = Vec3::new(0.0, 28.0, 0.0);
const INITIAL_ORBIT_DISTANCE: f32 = 101.735;

fn initial_orbit_transform() -> Transform {
    let position = INITIAL_TARGET + Vec3::Z * INITIAL_ORBIT_DISTANCE;
    Transform::from_translation(position).looking_at(INITIAL_TARGET, Vec3::Y)
}

impl Plugin for ViewerCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((MinimalPanOrbitCameraPlugin, FreeCameraPlugin))
            .add_systems(Startup, setup_scene)
            .add_systems(
                PreUpdate,
                pan_orbit_input.before(PanOrbitCamera::update_camera_positions),
            )
            .add_systems(
                Update,
                (
                    switch_controller
                        .after(super::ViewerSet::Mode)
                        .in_set(VoxelAnimSet::Controls),
                    sync_free_camera_input
                        .after(switch_controller)
                        .after(super::ViewerSet::Search),
                    refresh_orbit_target.after(VoxelAnimSet::Spawn),
                ),
            );
    }
}

#[derive(Component)]
pub(super) struct FixedOrbitTarget(Option<Vec3>);

pub(super) fn reset_orbit(
    mut cameras: Query<
        (&mut Transform, &mut PanOrbitCamera, &mut FixedOrbitTarget),
        With<ViewerCamera>,
    >,
) {
    for (mut transform, mut orbit, mut target) in &mut cameras {
        *transform = initial_orbit_transform();
        *orbit = pan_orbit_camera();
        target.0 = None;
    }
}

#[derive(Component)]
pub(super) struct ViewerCamera;

// Disabling Bevy's controller also releases a captured pointer for row clicks.
fn sync_free_camera_input(
    search: Res<super::ui::SearchState>,
    mut cameras: Query<&mut FreeCameraState, With<ViewerCamera>>,
) {
    for mut state in &mut cameras {
        if state.enabled == search.open {
            state.enabled = !search.open;
            state.velocity = Vec3::ZERO;
        }
    }
}

fn switch_controller(
    mode: Res<ViewerMode>,
    catalog: Res<LoadedCatalog>,
    partial: Option<Res<super::PartialGrid>>,
    mut commands: Commands,
    mut cameras: Query<(Entity, &mut Transform, &mut Projection), With<ViewerCamera>>,
) {
    if !mode.is_changed() || mode.is_added() && *mode == ViewerMode::SingleModel {
        return;
    }
    if *mode == ViewerMode::StressTest {
        let distance = stress_test::Grid::new(catalog.models.len()).camera_distance();
        let center = Vec3::new(0.0, 27.5, 0.0);
        let view_distance = if partial.is_some() {
            distance * 0.3
        } else {
            distance
        };
        let offset = Vec3::new(0.65, 0.8, 0.65) * view_distance;
        for (entity, mut transform, mut projection) in &mut cameras {
            transform.translation = center + offset;
            transform.look_at(center, Vec3::Y);
            if let Projection::Perspective(perspective) = &mut *projection {
                perspective.far = distance * 4.0;
            }
            commands
                .entity(entity)
                .remove::<PanOrbitCamera>()
                .remove::<FixedOrbitTarget>()
                .insert(FreeCamera {
                    walk_speed: 80.0,
                    run_speed: 240.0,
                    ..default()
                });
        }
    } else {
        for (entity, mut transform, mut projection) in &mut cameras {
            *transform = initial_orbit_transform();
            if let Projection::Perspective(perspective) = &mut *projection {
                perspective.far = 1000.0;
            }
            commands
                .entity(entity)
                .remove::<FreeCamera>()
                .remove::<FreeCameraState>()
                .insert((pan_orbit_camera(), FixedOrbitTarget(None)));
        }
    }
}

fn pan_orbit_camera() -> PanOrbitCamera {
    let mut camera = PanOrbitCamera::default();
    camera.enabled_motion.pan = false;
    camera.sensitivity = Sensitivity {
        orbit: Vec2 { x: 1.0, y: 1.0 },
        zoom: 3.0,
    };
    camera
}

fn refresh_orbit_target(
    selection: Res<ViewerSelection>,
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<&VoxelModelRef>,
    demo: Query<Entity, With<DemoCharacter>>,
    mut cameras: Query<(&mut FixedOrbitTarget, &mut Transform), With<PanOrbitCamera>>,
) {
    let Some(center) = selection
        .character
        .or_else(|| demo.single().ok())
        .and_then(|entity| characters.get(entity).ok())
        .and_then(|model| models.get(&model.0))
        .map(|model| model.rest_pose_center)
    else {
        return;
    };
    for (mut target, mut transform) in &mut cameras {
        if target.0 != Some(center) {
            // Translate the whole orbit to preserve the user's angle and zoom.
            transform.translation += center - target.0.unwrap_or(INITIAL_TARGET);
            target.0 = Some(center);
        }
    }
}

/// Orbit around the fixed model center without picking. Right-drag and A/D/Q/E
/// orbit; W/S zoom toward or away from the same center.
fn pan_orbit_input(
    time: Res<Time>,
    search: Res<super::ui::SearchState>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mut cameras: Query<(&mut PanOrbitCamera, &GlobalTransform, &FixedOrbitTarget)>,
) {
    if search.open {
        for (mut controller, _, _) in &mut cameras {
            controller.end_move();
        }
        return;
    }
    let zoom_in = keys.pressed(KeyCode::KeyW);
    let zoom_out = keys.pressed(KeyCode::KeyS);
    let axis = |positive: bool, negative: bool| f32::from(i8::from(positive) - i8::from(negative));
    let zoom_input = axis(zoom_in, zoom_out) * 2.0;
    let orbit_left = keys.pressed(KeyCode::KeyA);
    let orbit_right = keys.pressed(KeyCode::KeyD);
    let orbit_up = keys.pressed(KeyCode::KeyQ);
    let orbit_down = keys.pressed(KeyCode::KeyE);
    let keyboard_orbit_active = orbit_left || orbit_right || orbit_up || orbit_down;
    let keyboard_orbit_input = Vec2::new(axis(orbit_right, orbit_left), axis(orbit_up, orbit_down))
        * (360.0 * time.delta_secs());

    for (mut controller, transform, target) in &mut cameras {
        let Some(target_world) = target.0 else {
            continue;
        };
        let anchor_view = transform
            .to_matrix()
            .inverse()
            .transform_point3(target_world)
            .as_dvec3();

        let orbit_active = buttons.pressed(MouseButton::Right) || keyboard_orbit_active;
        if buttons.just_pressed(MouseButton::Right)
            || (keyboard_orbit_active && !controller.current_motion.is_orbiting())
        {
            controller.start_orbit(Some(anchor_view));
        }
        if !buttons.pressed(MouseButton::Right)
            && !keyboard_orbit_active
            && (keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::KeyS))
        {
            controller.start_zoom(Some(anchor_view));
        }
        if orbit_active {
            let mouse_input = if buttons.pressed(MouseButton::Right) {
                mouse_motion.delta
            } else {
                Vec2::ZERO
            };
            controller.send_screenspace_input(mouse_input + keyboard_orbit_input);
        }
        if zoom_input != 0.0 {
            controller.send_zoom_input(zoom_input);
        }
        let orbit_key_released = keys.just_released(KeyCode::KeyA)
            || keys.just_released(KeyCode::KeyD)
            || keys.just_released(KeyCode::KeyQ)
            || keys.just_released(KeyCode::KeyE);
        if !orbit_active && (buttons.just_released(MouseButton::Right) || orbit_key_released) {
            if zoom_input == 0.0 {
                controller.end_move();
            } else {
                controller.start_zoom(Some(anchor_view));
                controller.send_zoom_input(zoom_input);
            }
        }
        if zoom_input == 0.0
            && !orbit_active
            && (keys.just_released(KeyCode::KeyW) || keys.just_released(KeyCode::KeyS))
        {
            controller.end_move();
        }
    }
}

/// Creates the orbit camera with both voxel draws sharing colour and depth.
/// Installed automatically by [`super::ViewerPlugin`].
pub fn setup_scene(mut commands: Commands, mut gizmo_configs: ResMut<GizmoConfigStore>) {
    // Draw skeleton lines over the opaque voxel model so the full structure stays visible.
    let (gizmo_config, _) = gizmo_configs.config_mut::<DefaultGizmoConfigGroup>();
    gizmo_config.depth_bias = -1.0;
    commands.insert_resource(ClearColor(Color::srgb(0.10, 0.10, 0.12)));
    commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        FixedOrbitTarget(None),
        ViewerCamera,
        initial_orbit_transform(),
        pan_orbit_camera(),
    ));
}
