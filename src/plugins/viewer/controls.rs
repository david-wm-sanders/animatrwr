//! Playback and selection actions shared by keyboard shortcuts and picker rows.
use super::{
    AnimationViewer, ViewerMode, ViewerSet,
    benchmark::BenchmarkProgress,
    catalog::{CatalogSelection, activate_external_model},
    ui::SearchState,
};
use crate::{
    AnimationPlayer, AnimationSet, ClipTransition, VoxelRenderSettings, assets::VoxelAnimationAsset,
};
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};

pub(super) fn register(app: &mut App) {
    app.add_systems(
        Update,
        (display_shortcuts, model_shortcuts, playback_shortcuts)
            .in_set(ViewerSet::Shortcuts)
            .run_if(|search: Res<SearchState>| !search.open),
    );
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
            if !player.playing
                && let Some(&index) = animation.name_to_index.get(&player.clip_name)
            {
                let clip = &animation.clips[index];
                if !clip.looped && clip.end_time > 0.0 {
                    let reverse = player.speed * clip.speed < 0.0;
                    if reverse && player.time <= 0.0 {
                        player.time = clip.end_time;
                    } else if !reverse && player.time >= clip.end_time {
                        player.time = 0.0;
                    }
                }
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
                select_clip(&mut player, &mut transition, name);
            }
        }
    }
}
