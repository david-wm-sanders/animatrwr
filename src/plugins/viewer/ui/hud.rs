//! Stable selection rows and timed benchmark progress for both camera modes.
use super::super::{
    AnimationViewer, ViewerMode,
    benchmark::{BenchmarkPreset, BenchmarkProgress, Phase},
    camera::ViewerCamera,
    catalog::{DemoCharacter, ViewerSelection},
    i18n::Hud,
    settings::{Feedback, ViewerSettings},
};
use super::tools::{ACCENT, panel};
use bevy::feathers::display::label;
use bevy::prelude::*;
use bevy::text::ComputedTextBlock;
use bevy::ui::UiSystems;
use bevy_rwr_assets::VoxelAnimationAsset;
use bevy_voxel_anim::{
    VoxelAnimSet, VoxelCount, VoxelSpawnError,
    components::{AnimationPlayer, AnimationSet, VoxelModelRef, VoxelSpawnFailed},
};
use rwr_catalog::integration::LoadedCatalog;
use std::fmt::Write;

pub(super) fn register(app: &mut App) {
    app.add_systems(PostUpdate, fit_values.after(UiSystems::PostLayout));
    app.add_systems(Startup, setup_viewer_hud).add_systems(
        Update,
        (update_frame_stats, update_viewer_hud).after(VoxelAnimSet::Animate),
    );
}

#[derive(Component)]
pub(in crate::plugins::viewer) struct FrameStats {
    average_delta: f32,
    count: Option<usize>,
    count_label: String,
}

impl Default for FrameStats {
    fn default() -> Self {
        Self {
            average_delta: 1.0 / 60.0,
            count: None,
            count_label: String::new(),
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Field {
    Package,
    Animations,
    Model,
    Clip,
    Failure,
    Progress,
    Rejection,
}

#[derive(Component, Clone, Default)]
struct Heading;

#[derive(Default)]
struct HudCache {
    character: Option<Entity>,
    clip: String,
    failed: Option<Entity>,
}

fn line(field: Field, colour: Color) -> impl Scene {
    bsn! {
        @label("")
        field
        TextColor(colour)
        TextFont {font_size:FontSize::Px(14.)}
        Pickable::IGNORE
    }
}

fn heading(field: Field) -> impl Scene {
    bsn! {
        @line(field, Color::srgb_u8(172, 186, 209))
        Heading
        TextLayout::no_wrap()
        Node {justify_self:JustifySelf::End}
    }
}

fn value(field: Field) -> impl Scene {
    bsn! {
        @line(field, Color::srgb_u8(232, 237, 247))
        TextLayout::no_wrap()
    }
}

fn message(field: Field, colour: Color) -> impl Scene {
    bsn! {
        @line(field, colour)
        Node {grid_column:GridPlacement::span(2),max_width:Val::Vw(60.)}
    }
}

#[derive(Component, Clone, Default)]
pub(in crate::plugins::viewer) struct Status;

fn setup_viewer_hud(mut commands: Commands, assets: Res<AssetServer>) {
    let white = Color::srgb_u8(232, 237, 247);
    commands.spawn((
        FrameStats::default(),
        Text::default(),
        TextFont {
            font: bevy::text::FontSource::Handle(
                assets.load(bevy::feathers::constants::fonts::MONO),
            ),
            font_size: FontSize::Px(14.),
            ..default()
        },
        TextColor(white),
        TextShadow::default(),
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: px(12),
            bottom: px(8),
            ..default()
        },
    ));
    commands.spawn_scene(bsn! {
        @panel()
        Status
        bevy::picking::hover::Hovered
        Pickable::default()
        Node {
            position_type:PositionType::Absolute,
            top:px(12),left:px(12),
            display:Display::Grid, overflow:Overflow::clip_x(),
            grid_template_columns:RepeatedGridTrack::max_content::<Vec<RepeatedGridTrack>>(2),
            justify_items:JustifyItems::Start,
            padding:UiRect::axes(px(12),px(9)),
            column_gap:px(8),row_gap:px(3),
        }
        Children [
            @heading(Field::Package)
            --
            @value(Field::Package)
            --
            @heading(Field::Animations)
            --
            @value(Field::Animations)
            --
            @heading(Field::Model)
            --
            @value(Field::Model)
            --
            @heading(Field::Clip)
            --
            @value(Field::Clip)
            --
            @message(Field::Failure,Color::srgb_u8(255,211,110))
            --
            @message(Field::Progress,ACCENT)
            --
            @message(Field::Rejection,Color::srgb_u8(255,211,110))
        ]
    });
}

#[derive(bevy::ecs::system::SystemParam)]
struct HudData<'w, 's> {
    viewport: super::ViewerViewport<'w, 's>,
    scale: Res<'w, UiScale>,
    messages: Res<'w, Hud>,
    loading: Res<'w, rwr_catalog::integration::CatalogLoading>,
    package: Option<Res<'w, rwr_catalog::integration::ActivePackage>>,
    progress: Option<Res<'w, BenchmarkProgress>>,
    settings: Option<Res<'w, ViewerSettings>>,
    viewer: Res<'w, AnimationViewer>,
    catalog: Res<'w, LoadedCatalog>,
    selection: Res<'w, ViewerSelection>,
    mode: Res<'w, ViewerMode>,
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
    &'a VoxelCount,
);

fn update_viewer_hud(
    data: HudData,
    characters: Query<HudCharacter>,
    failures: Query<(Entity, &VoxelSpawnFailed, Has<DemoCharacter>)>,
    mut status: Single<(&mut Visibility, &mut Node), With<Status>>,
    mut fields: Query<(&Field, Has<Heading>, &mut Text, &mut Node), Without<Status>>,
    mut cache: Local<HudCache>,
) {
    let HudData {
        messages,
        progress,
        viewer,
        selection,
        ..
    } = &data;
    let was_hidden = *status.0 == Visibility::Hidden;
    status.0.set_if_neq(if viewer.show_ui {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if !viewer.show_ui {
        return;
    }
    // Reserve the top-right panel (270 px plus a 62 px gear and 8 px gap)
    // and 12 px of space at each edge and between the panels.
    let limit = data.viewport.size().map_or(Val::Auto, |size| {
        let reserve = if progress.is_some() {
            24.
        } else if data.settings.is_some() {
            376.
        } else {
            306.
        };
        px((size.x / data.scale.0 - reserve).max(0.))
    });
    let resized = status.1.max_width != limit;
    if resized {
        status.1.max_width = limit;
    }
    let refresh = messages.is_changed() || was_hidden || status.1.is_added() || resized;
    let failure = failures.iter().find(|(entity, _, demo)| {
        selection.character == Some(*entity) || (selection.character.is_none() && *demo)
    });
    let (model, clip) = selection_lines(
        &data,
        &characters,
        failure.map(|f| f.0),
        &mut cache,
        refresh,
    )
    .unzip();
    for (&field, heading, mut text, mut node) in &mut fields {
        let force = refresh || text.is_added();
        let value = match field {
            Field::Model | Field::Clip => {
                let line = if field == Field::Model { &model } else { &clip };
                let Some(value) = line.as_ref() else {
                    continue;
                };
                if heading {
                    if value.is_empty() {
                        String::new()
                    } else if field == Field::Model {
                        messages.msg_model_label()
                    } else {
                        messages.msg_clip_label()
                    }
                } else {
                    value.clone()
                }
            }
            Field::Failure => {
                if model.is_none() && !force {
                    continue;
                }
                // Keep the suggested action out of the truncated model-name row.
                match failure {
                    Some((_, failed, _)) if characters.is_empty() => {
                        spawn_failure(messages, &failed.reason)
                    }
                    _ => String::new(),
                }
            }
            Field::Package | Field::Animations | Field::Rejection => {
                let Some(line) = catalogue_line(field, heading, &data, force) else {
                    continue;
                };
                line
            }
            Field::Progress => {
                if let Some(progress) = progress {
                    if !force && !progress.is_changed() {
                        continue;
                    }
                    benchmark_text(messages, progress)
                } else {
                    String::new()
                }
            }
        };
        update_line(&mut text, &mut node, value);
    }
}

// Use the shaped text so narrow glyphs, accents and DPI affect the budget
// exactly as they do in the renderer. The picker retains the original names.
fn fit_values(
    panel: Single<&ComputedNode, With<Status>>,
    headings: Query<&ComputedNode, With<Heading>>,
    mut values: Query<(&Field, &ComputedTextBlock, &mut Text), Without<Heading>>,
) {
    let heading = headings.iter().map(|node| node.size().x).fold(0., f32::max);
    let scale = panel.inverse_scale_factor();
    let available = panel.content_box().width() - heading - 8. / scale;
    if available <= 0. {
        return;
    }
    for (field, block, mut text) in &mut values {
        let layout = block.buffer();
        if matches!(field, Field::Progress | Field::Rejection | Field::Failure)
            || layout.width() <= available + 1.
        {
            continue;
        }
        // Leave one em for the ellipsis and a little room for pixel rounding.
        let keep = (available - 16. / scale) * 0.5;
        let mut advance = 0.;
        let mut left = 0;
        let mut right = text.len();
        for run in layout.lines().flat_map(|line| line.runs()) {
            for cluster in run.clusters() {
                if advance >= layout.width() - keep {
                    right = right.min(cluster.text_range().start);
                }
                advance += cluster.advance();
                if advance <= keep {
                    left = cluster.text_range().end;
                }
            }
        }
        if left < right
            && let (Some(prefix), Some(suffix)) = (text.get(..left), text.get(right..))
        {
            text.0 = format!("{prefix}…{suffix}");
        }
    }
}

fn update_line(text: &mut Mut<Text>, node: &mut Mut<Node>, value: String) {
    let display = if value.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if node.display != display {
        node.display = display;
    }
    if ***text != value {
        ***text = value;
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct VisibilityStats<'w, 's> {
    diagnostics: Option<Res<'w, bevy_voxel_anim::diagnostics::VisibilityDiagnostics>>,
    status: Option<Res<'w, bevy_voxel_anim::VoxelRenderStatus>>,
    camera: Query<'w, 's, Entity, With<ViewerCamera>>,
}

fn update_frame_stats(
    feedback: Res<Feedback>,
    live: VisibilityStats,
    time: Res<Time>,
    viewer: Res<AnimationViewer>,
    messages: Res<Hud>,
    characters: Query<HudCharacter>,
    timing: Single<(&mut FrameStats, &mut Text, &mut Visibility)>,
) {
    let (mut stats, mut text, mut visibility) = timing.into_inner();
    let delta = time.delta_secs();
    if delta.is_finite() && delta > 0.0 {
        stats.average_delta += (delta - stats.average_delta) * 0.08;
    }
    if !viewer.show_ui || !feedback.show_statistics {
        stats.count = None;
        visibility.set_if_neq(Visibility::Hidden);
        return;
    }
    visibility.set_if_neq(Visibility::Inherited);
    let delta = stats.average_delta.max(0.000_001);
    let count = characters.iter().map(|(.., &VoxelCount(n))| n).sum();
    if stats.count != Some(count) || messages.is_changed() {
        stats.count_label = count_text(&messages, count);
        stats.count = Some(count);
    }
    let mut value = messages.msg_performance_frame_stats(
        format!("{:.1}", delta.recip()),
        format!("{:.2}", delta * 1000.),
    );
    value.push_str(" | ");
    value.push_str(&stats.count_label);
    if let Some(diagnostics) = live.diagnostics {
        let fade = live
            .status
            .as_deref()
            .and_then(|s| s.view(live.camera.single().ok()?))
            .filter(|view| view.has_indirect_fade());
        append_visibility(
            &mut value,
            &messages,
            &diagnostics,
            fade.map(|view| view.indirect),
        );
    }
    if **text != value {
        **text = value;
    }
}

fn append_visibility(
    text: &mut String,
    hud: &Hud,
    live: &bevy_voxel_anim::diagnostics::VisibilityDiagnostics,
    opaque_during_fade: Option<u32>,
) {
    use bevy_voxel_anim::diagnostics::{VisibilityMode, VisibilityReading};
    if live.mode == VisibilityMode::Off {
        return;
    }
    text.push('\n');
    if opaque_during_fade == Some(0) {
        text.push_str(&hud.msg_visibility_fade_only());
        return;
    }
    let label = match live.reading {
        VisibilityReading::Pending => hud.msg_visibility_pending(),
        VisibilityReading::Empty => hud.msg_visibility_counts("0", "0"),
        VisibilityReading::Bypassed => hud.msg_visibility_bypassed(),
        VisibilityReading::Unavailable => hud.msg_visibility_unavailable(),
        VisibilityReading::Sample {
            submitted,
            retained,
        } => {
            let grouped = |n: u32| {
                let mut result = String::new();
                write_count(&mut result, n as usize);
                result
            };
            hud.msg_visibility_counts(grouped(retained), grouped(submitted))
        }
    };
    text.push_str(&label);
    if opaque_during_fade.is_some() && !matches!(live.reading, VisibilityReading::Unavailable) {
        text.push_str(" | ");
        text.push_str(&hud.msg_visibility_fade_excluded());
    }
    if matches!(live.reading, VisibilityReading::Sample { .. }) {
        let mode = match live.mode {
            VisibilityMode::Points => hud.msg_visibility_points(),
            VisibilityMode::Depth => hud.msg_visibility_depth(),
            _ => return,
        };
        text.push_str(" | ");
        text.push_str(&mode);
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
        data.messages.msg_grid_model_count(catalog.models.len())
    } else if let Some((name, _)) = external_model {
        data.messages.msg_selection_indexed_name(
            format!("{}/{}", selection.active + 1, catalog.models.len()),
            name,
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
            .unwrap_or_else(|| data.messages.msg_character_embedded());
        data.messages.msg_selection_indexed_name("1/1", name)
    }
}

fn benchmark_text(hud: &Hud, progress: &BenchmarkProgress) -> String {
    let label = match progress.phase {
        Phase::Catalogue => hud.msg_benchmark_phase_catalogue(),
        Phase::SingleWarmup => hud.msg_benchmark_phase_single_warmup(),
        Phase::PlayingWarmup => hud.msg_benchmark_phase_playing_warmup(),
        Phase::PausedWarmup => hud.msg_benchmark_phase_paused_warmup(),
        Phase::Playing => hud.msg_benchmark_phase_playing(),
        Phase::Paused => hud.msg_benchmark_phase_paused(),
        Phase::Transitions => hud.msg_benchmark_phase_grid_transitions(),
    };
    let title = hud.msg_benchmark_title(match progress.preset {
        BenchmarkPreset::Quick => hud.msg_benchmark_preset_quick(),
        BenchmarkPreset::Standard => hud.msg_benchmark_preset_standard(),
    });
    if progress.total == 0 {
        format!("{title}\n{label}\n")
    } else {
        format!(
            "{title}\n{label} [{}/{}]\n",
            progress.current, progress.total
        )
    }
}

fn count_text(hud: &Hud, count: usize) -> String {
    let mut formatted = String::new();
    write_count(&mut formatted, count);
    hud.msg_voxel_count(formatted)
}

fn spawn_failure(messages: &Hud, reason: &VoxelSpawnError) -> String {
    messages.msg_character_spawn_failed(match reason {
        VoxelSpawnError::ClipNotFound(clip) => messages.msg_clip_not_found(clip),
        VoxelSpawnError::EmptyModel => messages.msg_character_empty(),
        _ => messages.msg_error_check_log(),
    })
}

fn selection_lines(
    data: &HudData,
    characters: &Query<HudCharacter>,
    failed: Option<Entity>,
    cache: &mut HudCache,
    force: bool,
) -> Option<(String, String)> {
    let HudData {
        messages,
        catalog,
        selection,
        ..
    } = data;
    let character = characters.iter().next();
    let Some((entity, model_ref, set, player, _)) = character.as_ref() else {
        if !force && cache.character.is_none() && cache.failed == failed && !selection.is_changed()
        {
            return None;
        }
        cache.character = None;
        cache.failed = failed;
        let value = if failed.is_some() {
            catalog.models.get(selection.active).map_or_else(
                || messages.msg_character_embedded(),
                |(name, _)| name.clone(),
            )
        } else {
            messages.msg_character_loading()
        };
        return Some((value, String::new()));
    };
    if !force
        && cache.character == Some(*entity)
        && cache.clip == player.clip_name
        && !model_ref.is_changed()
        && !set.is_changed()
        && !data.animations.is_changed()
        && !selection.is_changed()
        && !catalog.is_changed()
        && !data.mode.is_changed()
    {
        return None;
    }
    cache.character = Some(*entity);
    cache.clip.clone_from(&player.clip_name);
    let model = model_label(data, characters, model_ref);
    let animation = data.animations.get(&set.0);
    let position = animation
        .and_then(|a| a.name_to_index.get(&player.clip_name))
        .map_or(0, |&i| i + 1);
    let total = animation.map_or(0, |a| a.clips.len());
    let clip =
        messages.msg_selection_indexed_name(format!("{position}/{total}"), &player.clip_name);
    Some((model, clip))
}

pub(super) fn rejection_summary(
    messages: &Hud,
    rejected: &rwr_catalog::integration::Rejections,
) -> String {
    messages.msg_package_skipped_models(
        rejected.total(),
        rejected.incompatible.to_string(),
        rejected.failed.to_string(),
        rejected.wrong_type.to_string(),
    )
}

fn catalogue_line(field: Field, heading: bool, data: &HudData, force: bool) -> Option<String> {
    let HudData {
        messages,
        catalog,
        package,
        loading,
        ..
    } = data;
    Some(match field {
        Field::Package | Field::Animations => {
            if let Some(package) = package.as_ref().filter(|_| !catalog.models.is_empty()) {
                if !force && !package.is_changed() && !catalog.is_changed() {
                    return None;
                }
                match (field, heading) {
                    (Field::Package, true) => messages.msg_package_label(),
                    (Field::Package, false) => package.package.to_string(),
                    (_, true) => messages.msg_animation_library_label(),
                    (_, false) => package.library.to_string(),
                }
            } else {
                String::new()
            }
        }
        Field::Rejection => {
            let rejected = &loading.rejected;
            if !force && !catalog.is_changed() && !loading.is_changed() {
                return None;
            }
            if catalog.models.is_empty() || rejected.total() == 0 {
                String::new()
            } else {
                rejection_summary(messages, rejected)
            }
        }

        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrecognised_spawn_failures_use_localised_advice() {
        use crate::plugins::viewer::{i18n, tests::embedded_viewer};
        let mut app = embedded_viewer(App::new());
        let reason = VoxelSpawnError::InvalidBone {
            index: 4,
            bone: 18,
            supported: 17,
        };
        for expanded in [false, true] {
            if expanded {
                i18n::show_expanded_text(&mut app);
            }
            let message = spawn_failure(app.world().resource::<Hud>(), &reason);
            assert!(message.contains(if expanded {
                "Çhéçķ"
            } else {
                "Check the log"
            }));
            assert!(!message.contains(&reason.to_string()));
        }
    }

    #[test]
    fn benchmark_progress_translates_every_phase_and_preserves_counts() {
        use crate::plugins::viewer::{i18n, tests::embedded_viewer};
        let mut app = embedded_viewer(App::new());
        for expanded in [false, true] {
            if expanded {
                i18n::show_expanded_text(&mut app);
            }
            for (phase, english, extended) in [
                (
                    Phase::Catalogue,
                    "Loading catalogue...",
                    "[Löådïng·· cåtålögûé···...]",
                ),
                (Phase::SingleWarmup, "Single warmup", "[Sïnglé·· wårmûp··]"),
                (
                    Phase::PlayingWarmup,
                    "Playing warmup",
                    "[Plåyïng·· wårmûp··]",
                ),
                (Phase::PausedWarmup, "Paused warmup", "[Påûséd·· wårmûp··]"),
                (Phase::Playing, "Playing", "[Plåyïng··]"),
                (Phase::Paused, "Paused", "[Påûséd··]"),
                (
                    Phase::Transitions,
                    "Grid transitions",
                    "[Grïd· trånsïtïöns···]",
                ),
            ] {
                let loading = phase == Phase::Catalogue;
                app.insert_resource(BenchmarkProgress {
                    preset: BenchmarkPreset::Standard,
                    phase,
                    current: if loading { 0 } else { 2 },
                    total: if loading { 0 } else { 10 },
                    ..default()
                });
                app.update();
                let world = app.world_mut();
                let (_, text) = world
                    .query::<(&Field, &Text)>()
                    .iter(world)
                    .find(|(field, _)| **field == Field::Progress)
                    .unwrap();
                let (title, stage) = if expanded {
                    ("[Bénchmårk···: [Ståndård··]]", extended)
                } else {
                    ("Benchmark: Standard", english)
                };
                let count = if loading { "" } else { " [2/10]" };
                assert_eq!(
                    text.replace(['\u{2068}', '\u{2069}'], ""),
                    format!("{title}\n{stage}{count}\n")
                );
            }
        }
    }

    #[test]
    fn full_grid_groups_thousands_in_the_voxel_count() {
        let app = crate::plugins::viewer::tests::embedded_viewer(App::new());
        let value = count_text(app.world().resource::<Hud>(), 562_442);
        assert_eq!(
            value.replace(['\u{2068}', '\u{2069}'], ""),
            "Voxels: 562,442 gpu"
        );
    }

    #[test]
    fn live_counts_do_not_replace_the_scene_total() {
        use bevy_voxel_anim::diagnostics::{
            VisibilityDiagnostics, VisibilityMode, VisibilityReading,
        };
        let app = crate::plugins::viewer::tests::embedded_viewer(App::new());
        let hud = app.world().resource::<Hud>();
        let mut text = count_text(hud, 562_442);
        let mut live = VisibilityDiagnostics {
            mode: VisibilityMode::Counts,
            reading: VisibilityReading::Sample {
                submitted: 364_367,
                retained: 84_963,
            },
        };
        append_visibility(&mut text, hud, &live, None);
        assert_eq!(
            text.replace(['\u{2068}', '\u{2069}'], ""),
            "Voxels: 562,442 gpu\n84,963 retained / 364,367 submitted"
        );
        text.clear();
        append_visibility(&mut text, hud, &live, Some(1));
        assert!(text.ends_with(" | Fading characters excluded"));
        text.clear();
        live.reading = VisibilityReading::Bypassed;
        append_visibility(&mut text, hud, &live, Some(0));
        assert_eq!(text, "\nOnly fading characters visible");
    }
}
