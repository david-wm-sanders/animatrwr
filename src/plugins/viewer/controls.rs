//! Playback and selection actions shared by keyboard shortcuts and picker rows.
use super::{
    AnimationViewer, ViewerHollowing, ViewerMode, ViewerSet, VoxelHollowing,
    benchmark::BenchmarkProgress,
    catalog::{CatalogSelection, activate_external_model},
    ui::SearchState,
};
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::prelude::{
    AnimationPlayer, AnimationSet, ClipTransition, LoopMode, VoxelRenderSettings,
};

pub(super) fn register(app: &mut App) {
    app.add_systems(Update, select_hollowing.in_set(ViewerSet::Shortcuts));
    app.add_systems(
        Update,
        (display_shortcuts, model_shortcuts, playback_shortcuts)
            .in_set(ViewerSet::Shortcuts)
            .run_if(|search: Res<SearchState>| !search.open),
    );
}

fn select_hollowing(
    keys: Res<ButtonInput<KeyCode>>,
    mode: Res<ViewerMode>,
    search: Res<SearchState>,
    benchmark: Option<Res<BenchmarkProgress>>,
    mut hollowing: ResMut<ViewerHollowing>,
) {
    if mode.is_changed() {
        hollowing.active = match *mode {
            ViewerMode::SingleModel => VoxelHollowing::Disabled,
            ViewerMode::StressTest => hollowing.grid_default,
        };
    } else if benchmark.is_none() && !search.open && keys.just_pressed(KeyCode::F5) {
        hollowing.active = match hollowing.active {
            VoxelHollowing::Disabled => VoxelHollowing::Faces,
            VoxelHollowing::Faces => VoxelHollowing::Neighbours,
            VoxelHollowing::Neighbours => VoxelHollowing::Disabled,
        };
    }
}

pub(super) fn select_clip(
    player: &mut AnimationPlayer,
    transition: &mut ClipTransition,
    name: String,
) {
    player.play_clip(transition, name, 0.2);
}

fn display_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    benchmark: Option<Res<BenchmarkProgress>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut viewer: ResMut<AnimationViewer>,
    mut settings: ResMut<VoxelRenderSettings>,
    mut loop_mode: ResMut<LoopMode>,
) {
    if benchmark.is_none()
        && keys.just_pressed(KeyCode::KeyV)
        && let Ok(mut window) = windows.single_mut()
    {
        window.present_mode = match window.present_mode {
            PresentMode::AutoNoVsync => PresentMode::Fifo,
            _ => PresentMode::AutoNoVsync,
        };
    }
    if keys.just_pressed(KeyCode::KeyH) {
        viewer.show_ui = !viewer.show_ui;
    }
    if keys.just_pressed(KeyCode::KeyL) {
        loop_mode.0 = !loop_mode.0;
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
}

fn model_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    data: CatalogSelection,
    characters: Query<&AnimationPlayer>,
    mode: Res<ViewerMode>,
    mut commands: Commands,
) {
    let CatalogSelection {
        catalog,
        mut selection,
        animations,
    } = data;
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
                .map(|player| player.clip_name.clone());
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
}

fn playback_shortcuts(
    keys: Res<ButtonInput<KeyCode>>,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut characters: Query<(&AnimationSet, &mut AnimationPlayer, &mut ClipTransition)>,
) {
    for (set, mut player, mut transition) in &mut characters {
        let Some(animation) = animations.get(&set.0) else {
            continue;
        };
        if keys.just_pressed(KeyCode::Space) {
            if let Some(&index) = animation.name_to_index.get(&player.clip_name)
                && let Some(clip) = animation.clips.get(index)
                && let Some(time) = player.finished_clip_restart_time(clip)
            {
                player.time = time;
            }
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
                .map_or(f32::MAX, |&i| animation.clips[i].end_time);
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
                let next = if direction > 0 {
                    (current + 1) % count
                } else {
                    current.checked_sub(1).unwrap_or(count - 1)
                };
                let name = animation
                    .name_to_index
                    .iter()
                    .find_map(|(name, &idx)| {
                        (idx == next && name.parse::<usize>().is_err()).then(|| name.clone())
                    })
                    .unwrap_or_else(|| next.to_string());
                select_clip(&mut player, &mut transition, name);
            }
        }
    }
}
