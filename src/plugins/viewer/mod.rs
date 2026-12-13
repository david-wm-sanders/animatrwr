//! Optional interactive viewer, including catalog selection, controls and diagnostics.
mod camera;
mod stress_test;
pub use camera::setup_scene;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::picking::{Pickable, hover::PickingInteraction};

use bevy::prelude::*;
use crate::assets::*;
use crate::components::*;
mod catalog;
pub use catalog::{configure_rwr_source, DemoCharacter, DiscoveredRwrFiles};
use catalog::{ModelCatalog, ViewerSelection, activate_external_model};

use crate::plugins::voxel_anim::*;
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

#[derive(Resource, Default, Eq, PartialEq)]
enum ViewerMode {
    #[default]
    SingleModel,
    StressTest,
}

// Preserve input priority across independently registered viewer systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
enum ViewerSet {
    Mode,
    Search,
    Shortcuts,
}

/// Installs the interactive viewer after [`VoxelAnimPlugin`].
pub struct ViewerPlugin;

impl Plugin for ViewerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewerMode>()
            .configure_sets(Update, (ViewerSet::Mode, ViewerSet::Search, ViewerSet::Shortcuts).chain().in_set(VoxelAnimSet::Controls))
            .add_plugins((stress_test::StressTestPlugin, camera::ViewerCameraPlugin))
            .init_resource::<AnimationViewer>()
            .init_resource::<FrameStats>()
            .add_systems(
                Update,
                (search_picker.in_set(ViewerSet::Search), viewer_controls.in_set(ViewerSet::Shortcuts)),
            )
            .add_systems(Update, draw_stick_skeletons.in_set(VoxelAnimSet::DebugDraw));
        app.add_systems(Startup, (setup_viewer_hud, setup_search_picker))
            .add_systems(Update, update_frame_stats)
            .add_systems(Update, update_viewer_hud.after(update_frame_stats));
        catalog::register(app);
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
    mode: Res<ViewerMode>,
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
    if *mode == ViewerMode::SingleModel && catalog.models.len() > 1 {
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
    mode: Res<ViewerMode>,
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
        && *mode == ViewerMode::SingleModel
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

    if viewer.search_open && *mode == ViewerMode::SingleModel && let Some(choice) = selected {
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
    mode: Res<ViewerMode>,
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
            let model_line = if *mode == ViewerMode::StressTest {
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
            let camera_controls = if *mode == ViewerMode::StressTest {
                "CAMERA:\nRMB: Look around\nM: Toggle mouse capture\nW/A/S/D: Move\nQ/E: Down/up\nShift: Move faster\nScroll: Change speed"
            } else {
                "CAMERA:\nRMB: Orbit\nA/D: Orbit left/right\nQ/E: Orbit up/down\nW/S: Zoom in/out"
            };
            let model_controls = if *mode == ViewerMode::StressTest {
                "N/P: Previous/next clip\nSpace: Pause/resume\n,/.: Step one frame"
            } else {
                "F: Find model/animation\nK/M: Previous/next model\nN/P: Previous/next clip\nSpace: Pause/resume\n,/.: Step one frame"
            };
            let stress_controls = if *mode == ViewerMode::StressTest {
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
