//! Frame timing and the controls panel for both camera modes.
use super::super::{
    AnimationViewer, ViewerHollowing, ViewerMode, VoxelHollowing,
    benchmark::BenchmarkProgress,
    catalog::{DemoCharacter, ViewerSelection},
};
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::{
    LoopMode, VoxelAnimSet, VoxelCounts, VoxelRenderSettings,
    components::{AnimationPlayer, AnimationSet, VoxelModelRef, VoxelSpawnFailed},
};
use rwr_catalog::integration::LoadedCatalog;
use std::fmt::Write;

pub(super) fn register(app: &mut App) {
    app.init_resource::<FrameStats>()
        .add_systems(Startup, setup_viewer_hud)
        .add_systems(
            Update,
            (
                update_frame_stats,
                update_viewer_hud
                    .after(update_frame_stats)
                    .after(VoxelAnimSet::Animate),
            ),
        );
}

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

#[derive(Component)]
struct ViewerHud;

#[derive(Default)]
struct HudCache {
    automated: bool,
    vsync: Option<bool>,
    character: Option<Entity>,
    clip: String,
    playing: bool,
    body: String,
    content: String,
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
        Text::new("Loading model and animation…"),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::srgb(0.9, 0.93, 0.97)),
        ViewerHud,
    ));
}

#[derive(bevy::ecs::system::SystemParam)]
struct HudData<'w> {
    loading: Res<'w, rwr_catalog::integration::CatalogLoading>,
    package: Option<Res<'w, rwr_catalog::integration::ActivePackage>>,
    notice: Option<Res<'w, super::super::photo::Notice>>,
    progress: Option<Res<'w, BenchmarkProgress>>,
    settings: Res<'w, VoxelRenderSettings>,
    viewer: Res<'w, AnimationViewer>,
    hollowing: Res<'w, ViewerHollowing>,
    loop_mode: Res<'w, LoopMode>,
    catalog: Res<'w, LoadedCatalog>,
    selection: Res<'w, ViewerSelection>,
    mode: Res<'w, ViewerMode>,
    frame_stats: Res<'w, FrameStats>,
    asset_server: Res<'w, AssetServer>,
    animations: Res<'w, Assets<VoxelAnimationAsset>>,
}

#[expect(
    clippy::unwrap_used,
    reason = "Formatting HUD values into a String is infallible"
)]
fn write_count(text: &mut String, count: usize) {
    if count < 1_000 {
        write!(text, "{count}").unwrap();
    } else {
        write_count(text, count / 1_000);
        write!(text, ",{:03}", count % 1_000).unwrap();
    }
}

type HudCharacter<'a> = (
    Entity,
    Ref<'a, VoxelModelRef>,
    Ref<'a, AnimationSet>,
    &'a AnimationPlayer,
    &'a VoxelCounts,
);

#[expect(
    clippy::unwrap_used,
    reason = "Formatting HUD values into a String is infallible"
)]
fn update_viewer_hud(
    data: HudData,
    windows: Query<&Window, With<PrimaryWindow>>,
    characters: Query<HudCharacter>,
    failures: Query<(Entity, &VoxelSpawnFailed, Has<DemoCharacter>)>,
    mut hud: Query<(&mut Text, &mut Visibility), With<ViewerHud>>,
    mut cache: Local<HudCache>,
) {
    let HudData {
        loading,
        package,
        notice,
        progress,
        viewer,
        hollowing,
        catalog,
        selection,
        frame_stats,
        ..
    } = &data;
    let cache = &mut *cache;
    let Ok((mut text, mut visibility)) = hud.single_mut() else {
        return;
    };
    visibility.set_if_neq(if viewer.show_ui {
        Visibility::Visible
    } else {
        Visibility::Hidden
    });
    if !viewer.show_ui {
        cache.character = None;
        return;
    }
    cache.content.clear();
    let character = characters.iter().next();
    if character.is_some() || progress.is_some() {
        let fps = 1.0 / frame_stats.average_delta.max(0.000_001);
        let frame_ms = frame_stats.average_delta * 1000.0;
        writeln!(cache.content, "FPS: {fps:.1} ({frame_ms:.2} ms)").unwrap();
        let counts: VoxelCounts = characters.iter().map(|(.., counts)| *counts).sum();
        cache.content.push_str("Voxels: ");
        write_count(&mut cache.content, counts.gpu);
        cache.content.push_str(" gpu");
        if hollowing.active != VoxelHollowing::Disabled {
            cache.content.push_str(" / ");
            write_count(&mut cache.content, counts.source);
            write!(cache.content, " src ({:.2}%)", counts.reduction_percent()).unwrap();
        }
        cache.content.push('\n');
    }
    if let Some(package) = package.as_deref().filter(|_| !catalog.models.is_empty()) {
        writeln!(
            cache.content,
            "Package: {}\nAnimations: {} ({:?})",
            package.package, package.library, package.origin
        )
        .unwrap();
    }
    if let Some(progress) = progress {
        cache.content.push_str(&progress.text);
    }
    if !catalog.models.is_empty() && loading.rejected.total() > 0 {
        writeln!(cache.content, "{}", loading.rejected).unwrap();
    }
    if let Some(character) = character {
        let vsync = windows
            .single()
            .ok()
            .filter(|_| progress.is_none())
            .map(|window| window.present_mode != PresentMode::AutoNoVsync);
        refresh_body(cache, &data, &characters, character, vsync);
        cache.content.push_str(&cache.body);
    } else {
        cache.character = None;
        if let Some((_, failure, _)) = failures.iter().find(|(entity, _, demo)| {
            selection.character == Some(*entity) || (selection.character.is_none() && *demo)
        }) {
            let name = catalog
                .models
                .get(selection.active)
                .map_or("Embedded character", |(name, _)| name.as_str());
            write!(
                cache.content,
                "Model: {name}\nSpawn failed: {}\n\nH: Hide UI",
                failure.reason
            )
            .unwrap();
        } else {
            cache
                .content
                .push_str("VOXEL ANIMATOR\nLoading character…\n\nH  Hide this panel");
        }
    }
    if let Some(notice) = notice {
        write!(cache.content, "\n{}", notice.text).unwrap();
    }
    if **text != cache.content {
        (**text).clone_from(&cache.content);
    }
}

fn update_frame_stats(time: Res<Time>, mut frame_stats: ResMut<FrameStats>) {
    let delta = time.delta_secs();
    if delta.is_finite() && delta > 0.0 {
        frame_stats.average_delta += (delta - frame_stats.average_delta) * 0.08;
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "Formatting HUD values into a String is infallible"
)]
fn refresh_body(
    cache: &mut HudCache,
    data: &HudData,
    characters: &Query<HudCharacter>,
    (entity, model_ref, animation_set, player, _): HudCharacter,
    vsync: Option<bool>,
) {
    let HudData {
        progress,
        settings,
        hollowing,
        loop_mode,
        catalog,
        selection,
        mode,
        animations,
        ..
    } = data;
    // Playback time changes every frame but does not appear on the HUD.
    if cache.character != Some(entity)
        || cache.automated != progress.is_some()
        || hollowing.is_changed()
        || cache.vsync != vsync
        || cache.clip != player.clip_name
        || cache.playing != player.playing
        || model_ref.is_changed()
        || animation_set.is_changed()
        || settings.is_changed()
        || loop_mode.is_changed()
        || mode.is_changed()
        || catalog.is_changed()
        || selection.is_changed()
        || animations.is_changed()
    {
        cache.character = Some(entity);
        cache.automated = progress.is_some();
        cache.vsync = vsync;
        cache.clip.clone_from(&player.clip_name);
        cache.playing = player.playing;
        let model_line = model_label(data, characters, &model_ref);
        let animation = animations.get(&animation_set.0);
        let animation_position = animation
            .and_then(|asset| asset.name_to_index.get(&player.clip_name))
            .map_or(0, |&index| index + 1);
        let animation_total = animation.map_or(0, |asset| asset.clips.len());
        let camera_controls = if **mode == ViewerMode::StressTest {
            "CAMERA:\nRMB: Look around\nM: Toggle mouse capture\nW/A/S/D: Move\nQ/E: Down/up\nShift: Move faster\nScroll: Change speed"
        } else {
            "CAMERA:\nRMB: Orbit\nA/D: Orbit left/right\nQ/E: Orbit up/down\nW/S: Zoom in/out"
        };
        let model_controls = if **mode == ViewerMode::StressTest {
            "F: Find animation\nP/N: Previous/next clip\nSpace: Pause/resume/replay\n,/.: Step one frame"
        } else {
            "F: Find model/clip/package\nK/M: Previous/next model\nP/N: Previous/next clip\nSpace: Pause/resume/replay\n,/.: Step one frame"
        };
        let stress_controls = if **mode == ViewerMode::StressTest {
            "X: Exit stress test\n"
        } else {
            "X: Stress test\n"
        };
        let vsync_control = match vsync {
            Some(true) => "V: Toggle VSync (ON)\n",
            Some(false) => "V: Toggle VSync (OFF)\n",
            None => "",
        };
        let loop_label = if loop_mode.0 { "ON" } else { "OFF" };
        cache.body = format!(
            "{model_line}\nAnimation: [{animation_position}/{animation_total}] {}{}\n\n{camera_controls}\n\nANIMATION:\n{model_controls}\nL: Loop mode ({loop_label})\n\nOTHER:\n{stress_controls}G: Toggle skeleton\nB: Bypass skinning ({})\nC: Toggle model/bone colors ({})\n{vsync_control}H: Hide UI",
            player.clip_name,
            if player.playing { "" } else { " (paused)" },
            if settings.bypass_skinning {
                "ON"
            } else {
                "OFF"
            },
            if settings.bone_colors {
                "bone"
            } else {
                "model"
            },
        );
        if !cache.automated {
            write!(
                cache.body,
                "\n\nSPECIAL:\nF5: Voxel hollowing ({:?})",
                hollowing.active
            )
            .unwrap();
            if **mode == ViewerMode::SingleModel {
                cache.body.push_str("\nF12: Save photograph");
            }
        }
    }
}

fn model_label(
    data: &HudData,
    characters: &Query<HudCharacter>,
    model_ref: &VoxelModelRef,
) -> String {
    let HudData {
        mode,
        selection,
        catalog,
        asset_server,
        ..
    } = data;
    let external_model = selection
        .character
        .and_then(|entity| characters.get(entity).ok())
        .and_then(|_| catalog.models.get(selection.active));
    if **mode == ViewerMode::StressTest {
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
    }
}
