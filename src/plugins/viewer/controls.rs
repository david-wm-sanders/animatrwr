//! Playback and selection actions shared by keyboard shortcuts and picker rows.
use super::{
    AnimationViewer, ViewerMode, ViewerSet,
    benchmark::BenchmarkProgress,
    catalog::{CatalogSelection, activate_external_model},
    input::{Control, Frame},
    settings::{Playback, ViewerPreferences},
    ui::SearchState,
};
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::prelude::{
    AnimationPlayer, AnimationSet, ClipTransition, LoopMode, VoxelRenderSettings,
};

pub(super) fn register(app: &mut App) {
    app.add_systems(
        Startup,
        restore_playback.run_if(resource_exists::<ViewerPreferences>),
    )
    .add_observer(initial_speed);
    app.add_systems(
        Update,
        (
            display_shortcuts,
            rotation_shortcut,
            visibility_shortcut,
            model_shortcuts,
            playback_shortcuts,
        )
            .in_set(ViewerSet::Shortcuts)
            .run_if(|search: Res<SearchState>, frame: Res<Frame>| {
                frame.interactive && !search.open
            }),
    );
}

// Changing LoopMode during playback can restart a finished one-shot. Restore
// it only on launch, then let the toolbar own it for the whole session.
fn restore_playback(
    mut commands: Commands,
    prefs: Res<ViewerPreferences>,
    mut looping: ResMut<LoopMode>,
    startup: Option<ResMut<super::ViewerStartup>>,
) {
    looping.0 = prefs.playback.looping;
    if prefs.playback.start_paused {
        if let Some(mut startup) = startup {
            startup.paused = true;
        } else {
            commands.insert_resource(super::ViewerStartup {
                paused: true,
                ..default()
            });
        }
    }
}

// Covers deferred asset loads and character replacements without scanning the grid each frame.
fn initial_speed(
    added: On<Add<AnimationPlayer>>,
    prefs: Option<Res<ViewerPreferences>>,
    mut players: Query<&mut AnimationPlayer>,
) {
    if let Some(prefs) = prefs
        && let Ok(mut player) = players.get_mut(added.entity)
    {
        player.speed = prefs.playback.speed_percent / 100.;
    }
}

fn visibility_shortcut(
    frame: Res<Frame>,
    diagnostics: Option<ResMut<bevy_voxel_anim::diagnostics::VisibilityDiagnostics>>,
) {
    use bevy_voxel_anim::diagnostics::{VisibilityMode, VisibilityReading};
    if let Some(mut diagnostics) = diagnostics
        && frame.has(Control::Diagnostics)
    {
        diagnostics.mode = match diagnostics.mode {
            VisibilityMode::Off => VisibilityMode::Counts,
            VisibilityMode::Counts => VisibilityMode::Points,
            VisibilityMode::Points => VisibilityMode::Depth,
            VisibilityMode::Depth => VisibilityMode::Off,
        };
        diagnostics.reading = VisibilityReading::Pending;
    }
}

fn rotation_shortcut(frame: Res<Frame>, mut rotation: ResMut<bevy_voxel_anim::RotationSettings>) {
    use bevy_voxel_anim::RotationMethod;
    if frame.has(Control::Rotation) {
        rotation.method = match rotation.method {
            RotationMethod::ShortestArc => RotationMethod::LocalTransport,
            RotationMethod::LocalTransport => RotationMethod::CorrectedSlerp,
            RotationMethod::CorrectedSlerp => RotationMethod::ShortestArc,
        };
    }
}

/// Both navigation shortcuts and picker confirmations use the last applied duration.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct ClipChange<'w>(Option<Res<'w, ViewerPreferences>>);

impl ClipChange<'_> {
    pub(super) fn select(
        &self,
        player: &mut AnimationPlayer,
        transition: &mut ClipTransition,
        name: String,
    ) {
        let playback = self
            .0
            .as_ref()
            .map_or_else(Playback::default, |prefs| prefs.playback);
        player.play_clip(transition, name, playback.transition_seconds);
    }
}

fn display_shortcuts(
    frame: Res<Frame>,
    benchmark: Option<Res<BenchmarkProgress>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut viewer: ResMut<AnimationViewer>,
    mut settings: ResMut<VoxelRenderSettings>,
    mut loop_mode: ResMut<LoopMode>,
    mut remember: MessageWriter<super::settings::autosave::Remember>,
) {
    if benchmark.is_none()
        && frame.has(Control::Sync)
        && let Ok(mut window) = windows.single_mut()
    {
        window.present_mode = match window.present_mode {
            PresentMode::AutoNoVsync => PresentMode::Fifo,
            _ => PresentMode::AutoNoVsync,
        };
    }
    if frame.has(Control::Hud) {
        viewer.show_ui = !viewer.show_ui;
    }
    if frame.has(Control::Loop) {
        loop_mode.0 = !loop_mode.0;
    }
    if frame.has(Control::Skeleton) {
        viewer.show_sticks = !viewer.show_sticks;
        remember.write(super::settings::autosave::Remember::Skeleton(
            viewer.show_sticks,
        ));
        info!("Stick visualization: {}", viewer.show_sticks);
    }
    if frame.has(Control::BindPose) {
        settings.bypass_skinning = !settings.bypass_skinning;
        info!("Bind-pose render: {}", settings.bypass_skinning);
    }
}

fn model_shortcuts(
    frame: Res<Frame>,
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
        let next_model = frame.has(Control::NextModel);
        let previous_model = frame.has(Control::PrevModel);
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
    frame: Res<Frame>,
    change: ClipChange,
    animations: Res<Assets<VoxelAnimationAsset>>,
    mut characters: Query<(&AnimationSet, &mut AnimationPlayer, &mut ClipTransition)>,
) {
    for (set, mut player, mut transition) in &mut characters {
        let Some(animation) = animations.get(&set.0) else {
            continue;
        };
        if frame.has(Control::Play) {
            if let Some(&index) = animation.name_to_index.get(&player.clip_name)
                && let Some(clip) = animation.clips.get(index)
                && let Some(time) = player.finished_clip_restart_time(clip)
            {
                player.time = time;
            }
            player.playing = !player.playing;
        }
        if frame.has(Control::Back) {
            player.time = (player.time - 1.0 / 30.0).max(0.0);
            player.playing = false;
        }
        if frame.has(Control::Step) {
            let end = animation
                .name_to_index
                .get(&player.clip_name)
                .map_or(f32::MAX, |&i| animation.clips[i].end_time);
            player.time = (player.time + 1.0 / 30.0).min(end);
            player.playing = false;
        }
        let direction = if frame.has(Control::Next) {
            1
        } else if frame.has(Control::Previous) {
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
                change.select(&mut player, &mut transition, name);
            }
        }
    }
}
