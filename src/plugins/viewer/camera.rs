//! Both voxel layers share the viewer's depth buffer unless comparing legacy outlines.
use bevy::camera::visibility::RenderLayers;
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
    catalog::{DemoCharacter, ModelCatalog, ViewerSelection},
    stress_test,
};
use crate::{VoxelAnimSet, assets::VoxelModelAsset, components::VoxelModelRef};

pub(super) struct ViewerCameraPlugin;

const INITIAL_TARGET: Vec3 = Vec3::new(0.0, 28.0, 0.0);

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
                    #[cfg(feature = "legacy-outlines")]
                    sync_outline_projection.after(switch_controller),
                    sync_free_camera_input
                        .after(switch_controller)
                        .after(super::ViewerSet::Search),
                    refresh_orbit_target.after(VoxelAnimSet::Spawn),
                ),
            );
    }
}

#[derive(Component)]
struct FixedOrbitTarget(Option<Vec3>);

#[derive(Component)]
struct ViewerCamera;

#[cfg(feature = "legacy-outlines")]
#[derive(Component)]
struct OutlineCamera;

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

// ChildOf propagates transforms only. Orbit input adjusts the near plane in
// PreUpdate, and switching to the grid changes the far plane in Update.
#[cfg(feature = "legacy-outlines")]
fn sync_outline_projection(
    main: Query<&Projection, (Without<OutlineCamera>, Changed<Projection>)>,
    mut outlines: Query<(&ChildOf, &mut Projection), With<OutlineCamera>>,
) {
    for (parent, mut outline) in &mut outlines {
        if let Ok(projection) = main.get(parent.parent()) {
            *outline = projection.clone();
        }
    }
}

fn switch_controller(
    mode: Res<ViewerMode>,
    catalog: Res<ModelCatalog>,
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
            transform.translation = Vec3::new(55.0, 38.0, 85.0);
            transform.look_at(INITIAL_TARGET, Vec3::Y);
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
    let zoom_input = (zoom_in as i8 - zoom_out as i8) as f32 * 2.0;
    let orbit_left = keys.pressed(KeyCode::KeyA);
    let orbit_right = keys.pressed(KeyCode::KeyD);
    let orbit_up = keys.pressed(KeyCode::KeyQ);
    let orbit_down = keys.pressed(KeyCode::KeyE);
    let keyboard_orbit_active = orbit_left || orbit_right || orbit_up || orbit_down;
    let keyboard_orbit_input = Vec2::new(
        (orbit_right as i8 - orbit_left as i8) as f32,
        (orbit_up as i8 - orbit_down as i8) as f32,
    ) * (360.0 * time.delta_secs());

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
            if zoom_input != 0.0 {
                controller.start_zoom(Some(anchor_view));
                controller.send_zoom_input(zoom_input);
            } else {
                controller.end_move();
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

/// Creates the orbit camera with both voxel layers sharing colour and depth.
/// The temporary `legacy-outlines` feature restores a separate outline camera.
/// Installed automatically by [`super::ViewerPlugin`].
pub fn setup_scene(mut commands: Commands, mut gizmo_configs: ResMut<GizmoConfigStore>) {
    // Draw skeleton lines over the opaque voxel model so the full structure stays visible.
    let (gizmo_config, _) = gizmo_configs.config_mut::<DefaultGizmoConfigGroup>();
    gizmo_config.render_layers = RenderLayers::layer(0);
    gizmo_config.depth_bias = -1.0;
    commands.insert_resource(ClearColor(Color::srgb(0.10, 0.10, 0.12)));
    let mut main_camera = commands.spawn((
        Camera3d::default(),
        FixedOrbitTarget(None),
        ViewerCamera,
        Transform::from_xyz(55.0, 38.0, 85.0).looking_at(INITIAL_TARGET, Vec3::Y),
        pan_orbit_camera(),
    ));
    #[cfg(not(feature = "legacy-outlines"))]
    main_camera.insert(RenderLayers::from_layers(&[0, 1]));
    #[cfg(feature = "legacy-outlines")]
    {
        let main_camera = main_camera
            .insert((
                Camera {
                    clear_color: ClearColorConfig::None,
                    ..default()
                },
                RenderLayers::layer(0),
            ))
            .id();
        commands.spawn((
            Camera3d::default(),
            Camera {
                order: -1,
                ..default()
            },
            RenderLayers::layer(1),
            OutlineCamera,
            Transform::IDENTITY,
            ChildOf(main_camera),
        ));
    }
}
