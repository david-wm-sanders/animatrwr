//! Orbit and free-camera controls share one scene camera.
use super::input::{Frame, TAP_SECONDS};
use bevy::app::RunFixedMainLoopSystems;
use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraState};
use bevy::camera_controller::pan_orbit_camera::controller::component::Sensitivity;
use bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;
use bevy::camera_controller::{
    free_camera::rotate_freecam_to, pan_orbit_camera::controller::MinimalPanOrbitCameraPlugin,
};
mod grid;
use crate::plugins::{standard_camera, supports_linear_colour};
use bevy::prelude::*;
use bevy::render::{
    render_resource::TextureFormat,
    renderer::RenderAdapter,
    view::{DebandDither, Tonemapping},
};
pub(super) use grid::PointerLock;

use super::{
    ViewerMode,
    catalog::{DemoCharacter, ViewerSelection},
    settings::{CameraTuning, ViewerPreferences},
    stress_test,
};
use bevy_rwr_assets::VoxelModelAsset;
use bevy_voxel_anim::{
    VoxelAnimSet, VoxelPath, VoxelRasterCamera, VoxelRasterIssue, VoxelRasterReport,
    VoxelRenderPreferences, components::VoxelModelRef,
};
use rwr_catalog::integration::LoadedCatalog;

pub(super) struct ViewerCameraPlugin;

const INITIAL_TARGET: Vec3 = Vec3::new(0.0, 28.0, 0.0);
const INITIAL_ORBIT_DISTANCE: f32 = 101.735;
// Reference rates at 100%. Keys and buttons supply elapsed seconds.
const ORBIT_SPEED: f32 = 540.;
const ZOOM_SPEED: f32 = 120.;
const WHEEL_STEP: f32 = TAP_SECONDS * 5. * ZOOM_SPEED;
const GRID_WALK_SPEED: f32 = 80.;

fn initial_orbit_transform() -> Transform {
    let position = INITIAL_TARGET + Vec3::Z * INITIAL_ORBIT_DISTANCE;
    Transform::from_translation(position).looking_at(INITIAL_TARGET, Vec3::Y)
}

impl Plugin for ViewerCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MinimalPanOrbitCameraPlugin)
            .add_systems(
                RunFixedMainLoop,
                (grid::drive, rotate_freecam_to)
                    .chain()
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
            )
            .add_systems(Startup, setup_scene)
            .add_systems(PostStartup, configure_camera_colour)
            .add_systems(
                Update,
                report_profile.run_if(resource_exists::<bevy_voxel_anim::VoxelRenderStatus>),
            )
            .add_systems(
                PreUpdate,
                pan_orbit_input
                    .after(super::input::CollectInput)
                    .before(PanOrbitCamera::update_camera_positions),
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
                    refresh_orbit_target
                        .after(VoxelAnimSet::Spawn)
                        .before(VoxelAnimSet::Animate),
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
    dialog: Res<super::input::Dialog>,
    mut cameras: Query<&mut FreeCameraState, With<ViewerCamera>>,
) {
    for mut state in &mut cameras {
        let blocked = search.open || *dialog != super::input::Dialog::Closed;
        if state.enabled == blocked {
            state.enabled = !blocked;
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
                // Orbit scales the near plane with anchor distance. The free
                // camera must still see nearby actors after a long zoom out.
                perspective.near = PerspectiveProjection::default().near;
                perspective.far = distance * 4.0;
            }
            commands
                .entity(entity)
                .remove::<PanOrbitCamera>()
                .remove::<FixedOrbitTarget>()
                .insert((grid::PointerLock::default(), FreeCamera::default()));
        }
    } else {
        for (entity, mut transform, mut projection) in &mut cameras {
            *transform = initial_orbit_transform();
            if let Projection::Perspective(perspective) = &mut *projection {
                perspective.far = 1000.0;
            }
            commands
                .entity(entity)
                .remove::<(FreeCamera, grid::PointerLock)>()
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

fn pointer_delta(delta: Vec2, tuning: CameraTuning) -> Vec2 {
    let y = if tuning.invert_drag_y {
        -delta.y
    } else {
        delta.y
    };
    Vec2::new(delta.x, y) * (tuning.drag_percent / 100.)
}

// Shift only accelerates keys and their on-screen equivalents.
fn orbit_motion(frame: &Frame, tuning: CameraTuning) -> (Vec2, f32) {
    let speed = if frame.modifiers.fast {
        tuning.shift_multiplier
    } else {
        1.
    };
    let mut orbit = Vec2::new(frame.horizontal, frame.vertical)
        * (ORBIT_SPEED * speed * (tuning.orbit_percent / 100.));
    if frame.drag {
        orbit += pointer_delta(frame.delta, tuning);
    }
    // Enhanced Input supplies fractional wheel lines, independent of elapsed time.
    let zoom = frame.forward * speed * ZOOM_SPEED * (tuning.zoom_percent / 100.)
        + frame.wheel * WHEEL_STEP * (tuning.wheel_percent / 100.);
    (orbit, zoom)
}

/// Orbit around the fixed model center without picking. Right-drag and A/D/Q/E
/// orbit. W/S and the wheel zoom toward or away from the same center.
fn pan_orbit_input(
    frame: Res<Frame>,
    preferences: Option<Res<ViewerPreferences>>,
    mut cameras: Query<(&mut PanOrbitCamera, &GlobalTransform, &FixedOrbitTarget)>,
) {
    if !frame.camera_active() {
        for (mut controller, _, _) in &mut cameras {
            controller.end_move();
        }
        return;
    }
    let (orbit, zoom_input) =
        orbit_motion(&frame, preferences.map_or_else(default, |p| p.movement));
    let orbit_active = frame.drag || orbit != Vec2::ZERO;
    for (mut controller, transform, target) in &mut cameras {
        let Some(target_world) = target.0 else {
            continue;
        };
        let anchor_view = transform
            .to_matrix()
            .inverse()
            .transform_point3(target_world)
            .as_dvec3();

        if orbit_active {
            if !controller.current_motion.is_orbiting() {
                controller.start_orbit(Some(anchor_view));
            }
            controller.send_screenspace_input(orbit);
        } else if zoom_input != 0. {
            if !controller.current_motion.is_zooming_only() {
                controller.start_zoom(Some(anchor_view));
            }
        } else if controller.current_motion.is_zooming_only()
            || controller.current_motion.is_orbiting()
        {
            controller.end_move();
        }
        if zoom_input != 0. {
            controller.send_zoom_input(zoom_input);
        }
    }
}

// Select once from the requested profile. Compaction bypasses and opacity
// changes must not replace the target.
pub(super) fn configure_camera_colour(
    mut commands: Commands,
    camera: Single<Entity, With<ViewerCamera>>,
    adapter: Option<Res<RenderAdapter>>,
    preferences: Res<VoxelRenderPreferences>,
    benchmark: Option<Res<super::BenchmarkPreset>>,
    (raster, disable_oit): (
        Option<Res<bevy_voxel_anim::VoxelRasterBudget>>,
        Option<Res<super::DisableOitFades>>,
    ),
    mut exit: MessageWriter<AppExit>,
) {
    if preferences.path() == VoxelPath::VertexDirect {
        return;
    }
    let Some(adapter) = adapter else { return };
    if !supports_linear_colour(adapter.get_texture_format_features(TextureFormat::Rgba16Float)) {
        if benchmark.is_some() {
            error!(
                "LAB BENCH requires 4× MSAA and RGBA16F blending for Medium, High and Ultra. Try --graphics low."
            );
            exit.write(AppExit::error());
        } else {
            warn!("4× RGBA16F blending unavailable, keeping the viewer camera on sRGB");
        }
        return;
    }
    // Keep native blending linear through the MSAA resolve without changing
    // the voxel palette or requiring an HDR display.
    commands
        .entity(*camera)
        .insert((bevy::camera::Hdr, Tonemapping::None, DebandDither::Disabled));
    // Enabling proximity while already inside the fade band leaves no
    // approach frames for the private billboard shaders to compile.
    if benchmark.is_none() && raster.is_none() && !preferences.gpu_visibility() {
        commands
            .entity(*camera)
            .insert(bevy_voxel_anim::components::PrewarmVoxelCameraFade);
    }
    if preferences.compacts_voxels() {
        commands
            .entity(*camera)
            .insert((standard_camera(), bevy_voxel_anim::VoxelStandardCamera));
    }
    if raster.is_some() {
        commands
            .entity(*camera)
            .insert((standard_camera(), VoxelRasterCamera));
    }
    // Mark the interactive camera once so live fade toggles need no camera rebuild.
    if (raster.is_some() || preferences.compacts_voxels())
        && disable_oit.is_none()
        && benchmark.is_none()
    {
        commands
            .entity(*camera)
            .insert(bevy_msaa_oit::MsaaOit::default());
    }
    info!("Viewer camera uses linear RGBA16F with 4× MSAA");
}

/// Creates the orbit camera with both voxel draws sharing colour and depth.
/// Installed automatically by [`super::ViewerPlugin`].
pub fn setup_scene(
    mut commands: Commands,
    mut gizmo_configs: ResMut<GizmoConfigStore>,
    prefs: Option<Res<super::settings::ViewerPreferences>>,
) {
    // Draw skeleton lines over the opaque voxel model so the full structure stays visible.
    let (gizmo_config, _) = gizmo_configs.config_mut::<DefaultGizmoConfigGroup>();
    gizmo_config.depth_bias = -1.0;
    let appearance = prefs.as_deref().map_or_else(default, |p| p.appearance);
    commands.insert_resource(ClearColor(appearance.clear()));
    commands.insert_resource(appearance.selection_glow);
    commands.insert_resource(appearance.glow_range);
    if prefs.is_some() {
        commands.insert_resource(appearance.outlines());
    }
    commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        FixedOrbitTarget(None),
        ViewerCamera,
        initial_orbit_transform(),
        pan_orbit_camera(),
    ));
}

/// An Ultra request without a marker failed the camera format check at startup.
/// A marked camera can still be waiting for its first render report.
pub(super) fn raster_issue(
    marked: bool,
    report: Option<&VoxelRasterReport>,
) -> Option<VoxelRasterIssue> {
    match report {
        Some(r) if r.matches_request() => None,
        Some(r) => Some(r.issue.unwrap_or(VoxelRasterIssue::Incomplete)),
        None if marked => Some(VoxelRasterIssue::Pending),
        None => Some(VoxelRasterIssue::Device),
    }
}

/// Report the completed frame, not the existence of a camera marker. A private
/// fade may be the only submission, so its direct draw is not a failed remap.
fn report_profile(
    status: Res<bevy_voxel_anim::VoxelRenderStatus>,
    camera: Single<(Entity, Has<VoxelRasterCamera>), With<ViewerCamera>>,
    prefs: Res<VoxelRenderPreferences>,
    budget: Option<Res<bevy_voxel_anim::VoxelRasterBudget>>,
    mut last: Local<Option<(&'static str, &'static str, &'static str, &'static str)>>,
    mut last_ultra: Local<Option<(Option<VoxelPath>, Option<VoxelRasterIssue>)>>,
) {
    let (camera, marked) = *camera;
    let Some(r) = status.view(camera) else {
        return;
    };
    let ordinary = match r.active() {
        Some(VoxelPath::VertexDirect) => "vertex-direct",
        Some(VoxelPath::ComputeDirect) => "compute-direct",
        Some(VoxelPath::ComputeIndirect) => "compute-indirect",
        Some(VoxelPath::GpuIndirect) => "gpu-indirect",
        None => "mixed-or-empty",
    };
    if budget.is_some() {
        let result = status.raster(camera);
        let issue = raster_issue(marked, result);
        let route = (r.active(), issue);
        if *last_ultra != Some(route) && (r.expected > 0 || issue.is_none()) {
            if let Some(reason) = issue {
                info!(
                    "graphics=Ultra active={ordinary} outline=Classic reason={reason:?} raster={result:?}"
                );
            } else {
                info!(
                    "graphics=Ultra active=compute-raster outline=Standard reason=complete raster={result:?}"
                );
            }
            *last_ultra = Some(route);
        }
        return;
    }
    if !prefs.compacts_voxels() || r.expected == 0 {
        return;
    }
    let route = if !status.standard(camera) {
        (
            "High",
            ordinary,
            "Classic",
            "Standard unavailable or pending",
        )
    } else if r.compacted > 0 {
        ("High", "compact-indirect", "Standard", "complete")
    } else if r.issue.is_none() {
        ("High", "private-surface", "Standard", "opacity")
    } else {
        ("High", ordinary, "Standard", "unfiltered bypass")
    };
    if *last != Some(route) {
        info!(
            "graphics={} active={} outline={} reason={} detail={:?}",
            route.0, route.1, route.2, route.3, r.issue
        );
        *last = Some(route);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::viewer::tests::{embedded_viewer, send_world_key};
    use bevy::input::ButtonState::{Pressed, Released};

    #[test]
    fn linear_camera_requires_blending_and_four_sample_resolve() {
        use bevy::render::render_resource::{
            TextureFormatFeatureFlags, TextureFormatFeatures, TextureUsages,
        };
        let usages = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let flags = TextureFormatFeatureFlags::BLENDABLE
            | TextureFormatFeatureFlags::MULTISAMPLE_X4
            | TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE;
        let supported = |allowed_usages, flags| {
            supports_linear_colour(TextureFormatFeatures {
                allowed_usages,
                flags,
            })
        };
        assert!(supported(usages, flags));
        for usage in usages.iter() {
            assert!(!supported(usages - usage, flags));
        }
        for flag in flags.iter() {
            assert!(!supported(usages, flags - flag));
        }
    }

    #[test]
    fn orbit_tuning_separates_drag_wheel_and_elapsed_input() {
        let tuning = CameraTuning {
            orbit_percent: 50.,
            zoom_percent: 150.,
            wheel_percent: 75.,
            shift_multiplier: 2.,
            drag_percent: 200.,
            invert_drag_y: true,
            ..default()
        };
        let mut frame = Frame::default();
        frame.drag = true;
        frame.delta = Vec2::new(2., 4.);
        frame.wheel = 0.25;
        for fast in [false, true] {
            frame.modifiers.fast = fast;
            let speed = if fast { 2. } else { 1. };
            for seconds in [TAP_SECONDS, 1. / 20., 1. / 60., 1. / 120.] {
                frame.horizontal = seconds;
                frame.vertical = -seconds;
                frame.forward = seconds;
                let (orbit, zoom) = orbit_motion(&frame, tuning);
                let keys = Vec2::new(1., -1.) * (270. * speed * seconds);
                assert!(orbit.abs_diff_eq(keys + Vec2::new(4., -8.), 1e-4));
                assert!((zoom - (180. * speed * seconds + 9.375)).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn grid_tuning_preserves_wheel_speed_and_independent_drag() {
        use crate::plugins::viewer::settings::ViewerSettings;
        for seconds in [1. / 20., 1. / 60., 1. / 120.] {
            let mut prefs = ViewerSettings::load(false, || None).unwrap().saved;
            prefs.movement.walk_percent = 50.;
            prefs.movement.shift_multiplier = 2.5;
            prefs.movement.drag_percent = 150.;
            prefs.movement.invert_drag_y = true;
            let mut app = App::new();
            let mut time = Time::<()>::default();
            time.advance_by(std::time::Duration::from_secs_f32(seconds));
            app.insert_resource(prefs)
                .insert_resource(time)
                .init_resource::<Frame>()
                .add_systems(Update, grid::drive);
            let entity = app
                .world_mut()
                .spawn((
                    ViewerCamera,
                    Transform::default(),
                    FreeCamera::default(),
                    PointerLock::default(),
                ))
                .id();
            app.world_mut()
                .get_mut::<FreeCameraState>(entity)
                .unwrap()
                .enabled = true;
            let mut frame = app.world_mut().resource_mut::<Frame>();
            frame.interactive = true;
            frame.forward = TAP_SECONDS;
            frame.wheel = 0.5;
            app.update();
            let state = app.world().get::<FreeCameraState>(entity).unwrap();
            let multiplier = state.speed_multiplier;
            assert!(multiplier > 1.);
            let first = app.world().get::<Transform>(entity).unwrap().translation;
            assert!((first.z + 40. * multiplier * TAP_SECONDS).abs() < 1e-4);

            app.world_mut()
                .resource_mut::<ViewerPreferences>()
                .movement
                .walk_percent = 125.;
            let mut frame = app.world_mut().resource_mut::<Frame>();
            frame.forward = seconds;
            frame.wheel = 0.;
            frame.modifiers.fast = true;
            frame.drag = true;
            frame.delta = Vec2::new(2., 4.);
            app.update();
            let state = app.world().get::<FreeCameraState>(entity).unwrap();
            let config = app.world().get::<FreeCamera>(entity).unwrap();
            let moved = app.world().get::<Transform>(entity).unwrap().translation - first;
            assert!((moved.z + 250. * multiplier * seconds).abs() < 1e-4);
            assert!((state.pitch - 6. * config.sensitivity / 180.).abs() < 1e-5);
            assert!((state.yaw + 3. * config.sensitivity / 180.).abs() < 1e-5);
        }
    }

    #[test]
    fn orbit_and_zoom_scale_with_time_but_wheel_steps_ignore_time_and_shift() {
        use bevy::input::mouse::MouseScrollUnit::{Line, Pixel};
        for rate in [20., 60., 120.] {
            let mut app = embedded_viewer(App::new());
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(1. / rate),
            ));
            for key in [KeyCode::KeyA, KeyCode::KeyQ, KeyCode::KeyW] {
                send_world_key(app.world_mut(), key, "", Pressed, false);
            }
            for (state, speed) in [(Pressed, 3.), (Released, 1.)] {
                send_world_key(app.world_mut(), KeyCode::ShiftLeft, "", state, false);
                for (unit, amount, step) in [
                    (Line, 1., 50.),
                    (Line, -1., -50.),
                    (Pixel, 25., 12.5),
                    (Line, 0., 0.),
                ] {
                    let (orbit, zoom) = scroll(&mut app, unit, amount);
                    assert!(orbit.abs_diff_eq(Vec2::new(-540., 540.) * speed / rate, 1e-4));
                    assert!((zoom - (120. * speed / rate + step)).abs() < 1e-4);
                }
            }
        }
    }

    fn scroll(app: &mut App, unit: bevy::input::mouse::MouseScrollUnit, y: f32) -> (Vec2, f32) {
        app.world_mut()
            .write_message(bevy::input::mouse::MouseWheel {
                phase: bevy::input::touch::TouchPhase::Moved,
                unit,
                x: 0.,
                y,
                window: Entity::PLACEHOLDER,
            });
        app.update();
        orbit_motion(app.world().resource::<Frame>(), default())
    }

    #[test]
    fn single_view_wheel_yields_to_the_hud_and_search() {
        use crate::plugins::viewer::{tests::type_key, ui::Status};
        use bevy::{input::mouse::MouseScrollUnit::Line, picking::hover::Hovered};
        let mut app = embedded_viewer(App::new());
        let world = app.world_mut();
        let panel = world
            .query_filtered::<Entity, With<Status>>()
            .single(world)
            .unwrap();
        world.entity_mut(panel).insert(Hovered(true));
        assert!(scroll(&mut app, Line, 1.).1.abs() < f32::EPSILON);
        app.world_mut().entity_mut(panel).insert(Hovered(false));
        assert!((scroll(&mut app, Line, 1.).1 - 50.).abs() < 1e-5);
        type_key(&mut app, KeyCode::KeyF, "f");
        assert!(scroll(&mut app, Line, 1.).1.abs() < f32::EPSILON);
        type_key(&mut app, KeyCode::Escape, "");
        assert!(scroll(&mut app, Line, 0.).1.abs() < f32::EPSILON);
    }
}
