//! Optional interactive viewer, including catalog selection, controls and diagnostics.
use bevy::camera::visibility::RenderLayers;
use bevy::camera_controller::free_camera::{FreeCamera, FreeCameraState};
use bevy::camera_controller::pan_orbit_camera::controller::component::Sensitivity;
use bevy::camera_controller::pan_orbit_camera::prelude::PanOrbitCamera;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::{Pickable, hover::PickingInteraction};

use bevy::prelude::*;
use crate::assets::*;
use crate::components::*;
mod catalog;
pub use catalog::{configure_rwr_source, DemoCharacter, DiscoveredRwrFiles};
use catalog::{ModelCatalog, ViewerSelection, preferred_clip, activate_external_model};

use crate::plugins::voxel_anim::*;
use bevy::camera_controller::pan_orbit_camera::controller::MinimalPanOrbitCameraPlugin;

#[derive(Component)]
struct FixedOrbitTarget(Option<Vec3>);

#[derive(Component)]
struct ViewerCamera;

#[derive(Resource)]
struct FrameStats {
    average_delta: f32,
}

impl Default for FrameStats {
    fn default() -> Self {
        Self {
            average_delta: 1.0 / 60.0,
        }
    }
}

#[derive(Resource, Default)]
struct StressTestState {
    characters: Vec<Entity>,
    enabled: bool,
    clip_name: String,
}

/// Installs the interactive viewer after [`VoxelAnimPlugin`].
pub struct ViewerPlugin;

impl Plugin for ViewerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MinimalPanOrbitCameraPlugin)
            .add_plugins(bevy::camera_controller::free_camera::FreeCameraPlugin)
            .init_resource::<AnimationViewer>()
            .init_resource::<FrameStats>()
            .add_systems(
                Update,
                (stress_test_controls, search_picker, viewer_controls)
                    .chain()
                    .in_set(VoxelAnimSet::Controls),
            )
            .add_systems(Update, draw_stick_skeletons.in_set(VoxelAnimSet::DebugDraw));
        app.add_systems(Startup, (setup_viewer_hud, setup_search_picker))
            .add_systems(Update, update_frame_stats)
            .add_systems(Update, update_viewer_hud.after(update_frame_stats));
        catalog::register(app);
        app.init_resource::<StressTestState>().add_systems(Startup, setup_scene);
        app.add_systems(Update, initialize_orbit_target);
        app.add_systems(
            PreUpdate,
            pan_orbit_input.before(PanOrbitCamera::update_camera_positions),
        );
    }
}
// ----------------------------------------------
// Viewer controls and skeleton gizmos
// ----------------------------------------------

fn viewer_controls(
    mut settings: ResMut<VoxelRenderSettings>,
    keys: Res<ButtonInput<KeyCode>>,
    mut viewer: ResMut<AnimationViewer>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut characters: Query<(&AnimationSet, &mut AnimationPlayer, &mut ClipTransition)>,
    catalog: Res<ModelCatalog>,
    mut selection: ResMut<ViewerSelection>,
    stress: Res<StressTestState>,
    mut commands: Commands,
) {
    if viewer.search_open {
        return;
    }
    if keys.just_pressed(KeyCode::KeyH) {
        viewer.show_ui = !viewer.show_ui;
    }
    if keys.just_pressed(KeyCode::KeyG) {
        viewer.show_sticks = !viewer.show_sticks;
        info!("Stick visualization: {}", viewer.show_sticks);
    }
    if keys.just_pressed(KeyCode::KeyB) {
        settings.bypass_skinning = !settings.bypass_skinning;
        info!("Bind-pose render: {}", settings.bypass_skinning);
    }
    if keys.just_pressed(KeyCode::KeyC) {
        settings.bone_colors = !settings.bone_colors;
    }
    if !stress.enabled && catalog.models.len() > 1 {
        let next_model = keys.just_pressed(KeyCode::KeyM);
        let previous_model = keys.just_pressed(KeyCode::KeyK);
        if next_model || previous_model {
            let model_count = catalog.models.len();
            let index = if previous_model {
                (selection.active + model_count - 1) % model_count
            } else {
                (selection.active + 1) % model_count
            };
            let selected_clip = selection
                .character
                .and_then(|entity| characters.get(entity).ok())
                .map(|(_, player, _)| player.clip_name.clone());
            activate_external_model(
                &mut commands,
                &catalog,
                &mut selection,
                &animations,
                index,
                selected_clip.as_deref(),
            );
        }
    }
    for (set, mut player, mut transition) in &mut characters {
        let Some(animation) = animations.get(&set.0) else {
            continue;
        };
        if keys.just_pressed(KeyCode::Space) {
            player.playing = !player.playing;
        }
        if keys.just_pressed(KeyCode::Comma) {
            player.time = (player.time - 1.0 / 30.0).max(0.0);
            player.playing = false;
        }
        if keys.just_pressed(KeyCode::Period) {
            let end = animation
                .name_to_index
                .get(&player.clip_name)
                .map(|&i| animation.clips[i].end_time)
                .unwrap_or(f32::MAX);
            player.time = (player.time + 1.0 / 30.0).min(end);
            player.playing = false;
        }
        let direction =
            if keys.just_pressed(KeyCode::KeyN) || keys.just_pressed(KeyCode::ArrowRight) {
                1
            } else if keys.just_pressed(KeyCode::KeyP) || keys.just_pressed(KeyCode::ArrowLeft) {
                -1
            } else {
                0
            };
        if direction != 0 {
            let current = animation
                .name_to_index
                .get(&player.clip_name)
                .copied()
                .unwrap_or(0);
            let count = animation.clips.len();
            if count > 0 {
                let next =
                    (current as isize + direction as isize).rem_euclid(count as isize) as usize;
                let name = animation
                    .name_to_index
                    .iter()
                    .find_map(|(name, &idx)| {
                        (idx == next && name.parse::<usize>().is_err()).then(|| name.clone())
                    })
                    .unwrap_or_else(|| next.to_string());
                player.play_clip(&mut transition, name, 0.2);
            }
        }
    }
}

#[derive(Component)]
struct ViewerHud;

#[derive(Component)]
struct SearchPanel;

#[derive(Component)]
struct SearchQueryLabel;

#[derive(Component)]
struct SearchResultsContainer;

#[derive(Component)]
struct SearchResultEntry(SearchChoice);

#[derive(Component)]
struct SearchResultContent;

#[derive(Clone)]
enum SearchChoice {
    Model(usize),
    Animation(String),
}

#[derive(Component)]
struct StressTestCharacter;

fn stress_test_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut viewer: ResMut<AnimationViewer>,
    catalog: Res<ModelCatalog>,
    mut selection: ResMut<ViewerSelection>,
    mut stress: ResMut<StressTestState>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut commands: Commands,
    characters: Query<(Entity, &AnimationPlayer)>,
    mut cameras: Query<(Entity, &mut Transform, &mut Projection), With<ViewerCamera>>,
) {
    if !keys.just_pressed(KeyCode::KeyX) {
        return;
    }
    viewer.search_open = false;

    if !stress.enabled {
        let Some(animation_handle) = catalog.animations.clone() else {
            warn!("Stress test requires the external RWR model catalog");
            return;
        };
        let Some(animation) = animations.get(&animation_handle) else {
            warn!("Stress test animations are not ready");
            return;
        };
        if catalog.models.is_empty() {
            warn!("Stress test has no loaded RWR models");
            return;
        }

        let saved_player = selection
            .character
            .and_then(|entity| characters.get(entity).ok())
            .map(|(_, player)| player.clone());
        let clip_name = saved_player
            .as_ref()
            .map(|player| player.clip_name.clone())
            .filter(|name| animation.name_to_index.contains_key(name))
            .unwrap_or_else(|| preferred_clip(animation));
        let time = saved_player.as_ref().map_or(0.0, |player| player.time);
        let playing = saved_player.as_ref().is_none_or(|player| player.playing);
        let speed = saved_player.as_ref().map_or(1.0, |player| player.speed);

        if let Some(entity) = selection.character.take() {
            commands.entity(entity).despawn();
        }
        let columns = (catalog.models.len() as f32).sqrt().ceil() as usize;
        let rows = catalog.models.len().div_ceil(columns);
        let spacing = 65.0;
        let model_handles = catalog
            .models
            .iter()
            .map(|(_, handle)| handle.clone())
            .collect::<Vec<_>>();
        for (index, model) in model_handles.into_iter().enumerate() {
            let column = index % columns;
            let row = index / columns;
            let x = (column as f32 - (columns - 1) as f32 * 0.5) * spacing;
            let z = (row as f32 - (rows - 1) as f32 * 0.5) * spacing;
            let entity = spawn_voxel_character_with_playback(
                &mut commands,
                model,
                animation_handle.clone(),
                clip_name.clone(),
                Transform::from_xyz(x, 0.0, z),
                time,
                playing,
                speed,
            );
            commands.entity(entity).insert(StressTestCharacter);
            stress.characters.push(entity);
        }
        stress.clip_name = clip_name;
        stress.enabled = true;

        let columns_span = columns as f32 * spacing;
        let rows_span = rows as f32 * spacing;
        let half_span = columns_span.max(rows_span) * 0.5;
        let distance = (half_span * 3.5).max(180.0);
        let center = Vec3::new(0.0, 27.5, 0.0);
        let offset = Vec3::new(distance * 0.65, distance * 0.8, distance * 0.65);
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
        info!("Stress test enabled with {} models", catalog.models.len());
    } else {
        let player_state = stress
            .characters
            .iter()
            .find_map(|&entity| characters.get(entity).ok().map(|(_, player)| player.clone()));
        if let Some(player) = &player_state {
            stress.clip_name = player.clip_name.clone();
        }
        for entity in stress.characters.drain(..) {
            commands.entity(entity).despawn();
        }
        stress.enabled = false;

        if let (Some(animation_handle), Some((_, model_handle))) = (
            catalog.animations.clone(),
            catalog.models.get(selection.active),
        ) {
            if let Some(animation) = animations.get(&animation_handle) {
                let player = player_state.unwrap_or(AnimationPlayer {
                    clip_name: stress.clip_name.clone(),
                    time: 0.0,
                    playing: true,
                    speed: 1.0,
                });
                let clip_name = if animation.name_to_index.contains_key(&player.clip_name) {
                    player.clip_name
                } else {
                    preferred_clip(animation)
                };
                selection.character = Some(spawn_voxel_character_with_playback(
                    &mut commands,
                    model_handle.clone(),
                    animation_handle,
                    clip_name,
                    Transform::IDENTITY,
                    player.time,
                    player.playing,
                    player.speed,
                ));
            }
        }

        for (entity, mut transform, mut projection) in &mut cameras {
            transform.translation = Vec3::new(55.0, 38.0, 85.0);
            transform.look_at(Vec3::new(0.0, 28.0, 0.0), Vec3::Y);
            if let Projection::Perspective(perspective) = &mut *projection {
                perspective.far = 1000.0;
            }
            commands
                .entity(entity)
                .remove::<FreeCamera>()
                .remove::<FreeCameraState>()
                .insert((
                    pan_orbit_camera(),
                    FixedOrbitTarget(Some(Vec3::new(0.0, 28.0, 0.0))),
                ));
        }
        info!("Stress test disabled");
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

fn setup_search_picker(mut commands: Commands) {
    let panel = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(25),
                top: percent(8),
                width: percent(50),
                height: percent(84),
                padding: UiRect::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            },
            GlobalZIndex(100),
            BackgroundColor(Color::srgba(0.055, 0.065, 0.085, 0.98)),
            Visibility::Hidden,
            SearchPanel,
        ))
        .id();

    commands.entity(panel).with_children(|parent| {
        parent.spawn((
            Text::new("Find a model or animation"),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.96, 1.0)),
        ));
        parent.spawn((
            Node {
                width: percent(100),
                min_height: px(36),
                padding: UiRect::axes(px(10), px(7)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.14, 0.18)),
            Text::new("Type to search models and animations"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.86, 0.89, 0.94)),
            SearchQueryLabel,
        ));
        parent.spawn((
            Text::new("Click a result to select it | Esc to close"),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::srgb(0.62, 0.67, 0.75)),
        ));
        parent.spawn((
            Node {
                width: percent(100),
                flex_grow: 1.0,
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            SearchResultsContainer,
        ));
    });
}

fn search_picker(
    mut commands: Commands,
    mut keyboard: MessageReader<KeyboardInput>,
    mut viewer: ResMut<AnimationViewer>,
    catalog: Res<ModelCatalog>,
    mut selection: ResMut<ViewerSelection>,
    stress: Res<StressTestState>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut characters: Query<(Entity, &AnimationSet, &mut AnimationPlayer, &mut ClipTransition)>,
    mut panels: Query<&mut Visibility, With<SearchPanel>>,
    mut query_text: Query<&mut Text, With<SearchQueryLabel>>,
    results_container: Query<Entity, With<SearchResultsContainer>>,
    result_rows: Query<Entity, With<SearchResultContent>>,
    clicked_rows: Query<(&PickingInteraction, &SearchResultEntry), Changed<PickingInteraction>>,
    mut row_backgrounds: Query<(&PickingInteraction, &mut BackgroundColor), With<SearchResultEntry>>,
    mut previous_results: Local<String>,
) {
    let keyboard_events = keyboard.read().cloned().collect::<Vec<_>>();
    for (interaction, mut color) in &mut row_backgrounds {
        color.0 = match interaction {
            PickingInteraction::Pressed => Color::srgb(0.22, 0.34, 0.48),
            PickingInteraction::Hovered => Color::srgb(0.16, 0.21, 0.29),
            PickingInteraction::None => Color::srgb(0.09, 0.11, 0.15),
        };
    }

    let mut selected = None;
    for (interaction, entry) in &clicked_rows {
        if *interaction == PickingInteraction::Pressed {
            selected = Some(entry.0.clone());
            break;
        }
    }

    if !viewer.search_open
        && !stress.enabled
        && keyboard_events
            .iter()
            .any(|event| event.state == ButtonState::Pressed && event.key_code == KeyCode::KeyF)
    {
        viewer.search_open = true;
        viewer.search_query.clear();
        previous_results.clear();
    } else if viewer.search_open {
        for event in &keyboard_events {
            if event.state != ButtonState::Pressed {
                continue;
            }
            match &event.logical_key {
                Key::Escape => viewer.search_open = false,
                Key::Backspace => {
                    viewer.search_query.pop();
                    previous_results.clear();
                }
                _ => {
                    if let Some(text) = &event.text
                        && !text.chars().any(char::is_control)
                    {
                        viewer.search_query.push_str(text);
                        previous_results.clear();
                    }
                }
            }
        }
    }

    if viewer.search_open && !stress.enabled && let Some(choice) = selected {
        let character = selection
            .character
            .filter(|entity| characters.get(*entity).is_ok())
            .or_else(|| characters.iter().next().map(|(entity, ..)| entity));
        match choice {
            SearchChoice::Model(index) => {
                let selected_clip = character.and_then(|entity| {
                    characters
                        .get(entity)
                        .ok()
                        .map(|(_, _, player, _)| player.clip_name.clone())
                });
                activate_external_model(
                    &mut commands,
                    &catalog,
                &mut selection,
                    &animations,
                    index,
                    selected_clip.as_deref(),
                );
            }
            SearchChoice::Animation(name) => {
                if let Some(entity) = character
                    && let Ok((_, _, mut player, mut transition)) = characters.get_mut(entity)
                {
                    player.play_clip(&mut transition, name, 0.2);
                }
            }
        }
        viewer.search_open = false;
    }

    for mut visibility in &mut panels {
        *visibility = if viewer.search_open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    for mut text in &mut query_text {
        let content = if viewer.search_query.is_empty() {
            "Type to search models and animations".to_owned()
        } else {
            format!("> {}", viewer.search_query)
        };
        if **text != content {
            **text = content;
        }
    }
    if !viewer.search_open {
        return;
    }

    let animation_handle = catalog
        .animations
        .clone()
        .or_else(|| characters.iter().next().map(|(_, set, ..)| set.0.clone()));
    let Some(animation) = animation_handle.as_ref().and_then(|handle| animations.get(handle)) else {
        return;
    };
    let query = viewer.search_query.to_lowercase();
    let mut matches = catalog
        .models
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| name.to_lowercase().contains(&query))
        .map(|(index, (name, _))| {
            (
                format!("MODEL  -  {name}"),
                SearchChoice::Model(index),
            )
        })
        .chain(
            animation
                .name_to_index
                .iter()
                .filter(|(name, index)| {
                    **index < animation.clips.len()
                        && name.parse::<usize>().is_err()
                        && name.to_lowercase().contains(&query)
                })
                .map(|(name, _)| {
                    (
                        format!("ANIMATION  -  {name}"),
                        SearchChoice::Animation(name.clone()),
                    )
                }),
        )
        .collect::<Vec<_>>();
    matches.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    matches.truncate(24);
    let signature = if matches.is_empty() {
        "<no-results>".to_owned()
    } else {
        matches
            .iter()
            .map(|(label, _)| label.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    if signature == *previous_results {
        return;
    }
    *previous_results = signature;

    for row in &result_rows {
        commands.entity(row).despawn();
    }
    let Some(container) = results_container.iter().next() else {
        return;
    };
    commands.entity(container).with_children(|parent| {
        if matches.is_empty() {
            parent.spawn((
                Text::new("No matching models or animations"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.73, 0.8)),
                SearchResultContent,
            ));
        }
        for (label, choice) in matches {
            parent
                .spawn((
                    Node {
                        width: percent(100),
                        min_width: percent(100),
                        height: px(30),
                        align_items: AlignItems::Center,
                        padding: UiRect::horizontal(px(8)),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.09, 0.11, 0.15)),
                    Pickable::default(),
                    SearchResultContent,
                    SearchResultEntry(choice),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.9, 0.92, 0.97)),
                        Pickable::IGNORE,
                    ));
                });
        }
    });
}

fn setup_viewer_hud(mut commands: Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: px(12),
            top: px(12),
            width: px(360),
            padding: UiRect::all(px(8)),
            ..default()
        },
        // BackgroundColor(Color::srgba(0.035, 0.045, 0.06, 0.88)),
        Text::new("Loading model and animation…"),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::srgb(0.9, 0.93, 0.97)),
        ViewerHud,
    ));
}

fn update_viewer_hud(
    settings: Res<VoxelRenderSettings>,
    viewer: Res<AnimationViewer>,
    catalog: Res<ModelCatalog>,
    selection: Res<ViewerSelection>,
    stress: Res<StressTestState>,
    frame_stats: Res<FrameStats>,
    asset_server: Res<AssetServer>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    characters: Query<(&VoxelModelRef, &AnimationSet, &AnimationPlayer)>,
    mut hud: Query<(&mut Text, &mut Visibility), With<ViewerHud>>,
) {
    let content = characters
        .iter()
        .next()
        .map(|(model_ref, animation_set, player)| {
            let fps = 1.0 / frame_stats.average_delta.max(0.000_001);
            let frame_ms = frame_stats.average_delta * 1000.0;
            let external_model = selection
                .character
                .and_then(|entity| characters.get(entity).ok())
                .and_then(|_| catalog.models.get(selection.active));
            let model_line = if stress.enabled {
                format!("Model: LAB BENCH ({} models)", catalog.models.len())
            } else if let Some((name, _)) = external_model {
                format!(
                    "Model: [{}/{}] {}",
                    selection.active + 1,
                    catalog.models.len(),
                    name
                )
            } else {
                let name = asset_server
                    .get_path(model_ref.0.id())
                    .and_then(|path| {
                        path.path()
                            .file_stem()
                            .and_then(|name| name.to_str())
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| "Unknown model".to_owned());
                format!("Model: [1/1] {name}")
            };
            let animation = animations.get(&animation_set.0);
            let animation_position = animation
                .and_then(|asset| asset.name_to_index.get(&player.clip_name))
                .map(|&index| index + 1)
                .unwrap_or(0);
            let animation_total = animation.map_or(0, |asset| asset.clips.len());
            let camera_controls = if stress.enabled {
                "CAMERA:\nRMB: Look around\nM: Toggle mouse capture\nW/A/S/D: Move\nQ/E: Down/up\nShift: Move faster\nScroll: Change speed"
            } else {
                "CAMERA:\nRMB: Orbit\nA/D: Orbit left/right\nQ/E: Orbit up/down\nW/S: Zoom in/out"
            };
            let model_controls = if stress.enabled {
                "N/P: Previous/next clip\nSpace: Pause/resume\n,/.: Step one frame"
            } else {
                "F: Find model/animation\nK/M: Previous/next model\nN/P: Previous/next clip\nSpace: Pause/resume\n,/.: Step one frame"
            };
            let stress_controls = if stress.enabled {
                "X: Exit stress test\n"
            } else {
                "X: Stress test\n"
            };
            format!(
                "FPS: {fps:.1} ({frame_ms:.2} ms)\n{model_line}\nAnimation: [{animation_position}/{animation_total}] {}{}\n\n{camera_controls}\n\nANIMATION:\n{model_controls}\n\nOTHER:\n{stress_controls}G: Toggle skeleton\nB: Bypass skinning ({})\nC: Toggle model/bone colors ({})\nH: Hide UI",
                player.clip_name,
                if player.playing { "" } else { " (paused)" },
                if settings.bypass_skinning { "ON" } else { "OFF" },
                if settings.bone_colors { "bone" } else { "model" },
            )
        })
        .unwrap_or_else(|| {
            "VOXEL ANIMATOR\nLoading character…\n\nH  Hide this panel".to_owned()
        });

    for (mut text, mut visibility) in &mut hud {
        if **text != content {
            **text = content.clone();
        }
        *visibility = if viewer.show_ui {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn update_frame_stats(time: Res<Time>, mut frame_stats: ResMut<FrameStats>) {
    let delta = time.delta_secs();
    if delta.is_finite() && delta > 0.0 {
        frame_stats.average_delta += (delta - frame_stats.average_delta) * 0.08;
    }
}

fn draw_stick_skeletons(
    settings: Res<VoxelRenderSettings>,
    viewer: Res<AnimationViewer>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<(
        &AnimationSet,
        &VoxelModelRef,
        &AnimationPlayer,
        &GlobalTransform,
    )>,
    mut gizmos: Gizmos,
) {
    if !viewer.show_sticks {
        return;
    }
    for (set, model_ref, player, transform) in &characters {
        let Some(model) = models.get(&model_ref.0) else {
            continue;
        };
        if settings.bypass_skinning {
            for &(start, end) in &model.stick_particle_indices {
                let (Some(&from), Some(&to)) = (
                    model.rest_particle_positions.get(start),
                    model.rest_particle_positions.get(end),
                ) else {
                    continue;
                };
                gizmos.line(
                    transform.transform_point(from),
                    transform.transform_point(to),
                    Color::srgb(0.2, 0.9, 0.35),
                );
            }
            continue;
        }
        let Some(animation) = animations.get(&set.0) else {
            continue;
        };
        let Some(&idx) = animation.name_to_index.get(&player.clip_name) else {
            continue;
        };
        let Some((a, b, amount)) = sample_clip(&animation.clips[idx], player.time) else {
            continue;
        };
        for &(start, end) in &model.stick_particle_indices {
            let (Some(a0), Some(a1), Some(b0), Some(b1)) = (
                a.positions.get(start),
                b.positions.get(start),
                a.positions.get(end),
                b.positions.get(end),
            ) else {
                continue;
            };
            let from = transform.transform_point(a0.lerp(*a1, amount));
            let to = transform.transform_point(b0.lerp(*b1, amount));
            gizmos.line(from, to, Color::srgb(0.2, 0.9, 0.35));
        }
    }
}

fn initialize_orbit_target(
    models: Res<Assets<VoxelModelAsset>>,
    characters: Query<&VoxelModelRef>,
    mut cameras: Query<&mut FixedOrbitTarget, With<PanOrbitCamera>>,
) {
    for mut target in &mut cameras {
        if target.0.is_some() {
            continue;
        }
        if let Some(center) = characters
            .iter()
            .filter_map(|model_ref| models.get(&model_ref.0))
            .map(|model| model.rest_pose_center)
            .next()
        {
            target.0 = Some(center);
        }
    }
}

/// Orbit around the fixed model center without picking. Right-drag and A/D/Q/E
/// orbit; W/S zoom toward or away from the same center.
fn pan_orbit_input(
    time: Res<Time>,
    viewer: Res<AnimationViewer>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse_motion: Res<AccumulatedMouseMotion>,
    mut cameras: Query<(&mut PanOrbitCamera, &GlobalTransform, &FixedOrbitTarget)>,
) {
    if viewer.search_open {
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

pub fn setup_scene(mut commands: Commands, mut gizmo_configs: ResMut<GizmoConfigStore>) {
    // Draw skeleton lines over the opaque voxel model so the full structure stays visible.
    let (gizmo_config, _) = gizmo_configs.config_mut::<DefaultGizmoConfigGroup>();
    gizmo_config.render_layers = RenderLayers::layer(0);
    gizmo_config.depth_bias = -1.0;
    commands.insert_resource(ClearColor(Color::srgb(0.10, 0.10, 0.12)));
    let main_camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: 0,
                clear_color: ClearColorConfig::None,
                ..default()
            },
            RenderLayers::layer(0),
            FixedOrbitTarget(None),
            ViewerCamera,
            Transform::from_xyz(55.0, 38.0, 85.0).looking_at(Vec3::new(0.0, 28.0, 0.0), Vec3::Y),
            pan_orbit_camera(),
        ))
        .id();
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: -1,
            ..default()
        },
        RenderLayers::layer(1),
        Transform::IDENTITY,
        ChildOf(main_camera),
    ));
}
