//! Automated LAB BENCH run. Measure wall time between consecutive Update
//! boundaries, including renderer backpressure, without using the smoothed HUD.
use super::{ViewerMode, ViewerSet, catalog::CatalogSelection};
use bevy::{prelude::*, winit::WinitSettings};
use bevy_voxel_anim::{
    SkinnedBillboardMaterial, VoxelCount, VoxelGeometryCache, components::AnimationPlayer,
};
use rwr_catalog::integration::{ActivePackage, CatalogLoading};
use std::time::{Duration, Instant};

const CLIP: &str = "running";
/// Insert before adding [`LabBenchPlugin`] to select the measurement window.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum BenchmarkPreset {
    /// Routine checks with 30 warmup frames, 250 samples per state and three cycles.
    #[default]
    Quick,
    /// Longer measurements with 120 warmup frames, 500 samples per state and ten cycles.
    Standard,
}

impl BenchmarkPreset {
    fn warmup(self) -> usize {
        match self {
            Self::Quick => 30,
            Self::Standard => 120,
        }
    }
    fn frames(self) -> usize {
        match self {
            Self::Quick => 250,
            Self::Standard => 500,
        }
    }
    fn cycles(self) -> usize {
        match self {
            Self::Quick => 3,
            Self::Standard => 10,
        }
    }
}
// Include deferred render work without claiming to measure presentation latency.
const TRANSITION: usize = 5;
const SETTLE: usize = 30;

/// Drives the viewer through a fixed workload, prints timings and exits.
/// Add after [`super::ViewerPlugin`] with an external RWR catalogue.
pub struct LabBenchPlugin;

/// Select a closer view of the centre of the grid for culling benchmarks.
#[derive(Resource)]
pub struct PartialGrid;

impl Plugin for LabBenchPlugin {
    #[expect(
        clippy::print_stdout,
        reason = "The benchmark emits workload metadata, cache diagnostics and timing CSV on stdout"
    )]
    fn build(&self, app: &mut App) {
        println!(
            "LAB BENCH partial_grid={}",
            app.world().contains_resource::<PartialGrid>()
        );
        let rotation = app
            .world()
            .get_resource::<bevy_voxel_anim::RotationSettings>()
            .copied()
            .unwrap_or_default();
        println!("LAB BENCH rotation={rotation}");
        app.insert_resource(WinitSettings::continuous())
            .init_resource::<BenchmarkPreset>()
            .init_resource::<BenchmarkProgress>()
            .init_resource::<Run>()
            .add_systems(
                Update,
                (drive, update_progress).chain().before(ViewerSet::Mode),
            )
            .add_systems(Last, (report_geometry, count_material_writes));
    }
}

// Asset events arrive in PostUpdate. Each frame's interval ends at the
// following Update, so include the frame that starts the first sample.
fn count_material_writes(
    preset: Res<BenchmarkPreset>,
    mut events: MessageReader<AssetEvent<SkinnedBillboardMaterial>>,
    mut run: ResMut<Run>,
) {
    let writes = events
        .read()
        .filter(|event| matches!(event, AssetEvent::Modified { .. }))
        .count();
    if run.frame >= preset.warmup() {
        match run.stage {
            Stage::Playing => run.playing_writes += writes,
            Stage::Paused => run.paused_writes += writes,
            _ => {}
        }
    }
}

// Snapshot during settling frames so logging stays outside the timing windows.
#[expect(
    clippy::print_stdout,
    reason = "The benchmark emits workload metadata, cache diagnostics and timing CSV on stdout"
)]
fn report_geometry(
    run: Res<Run>,
    cache: Res<VoxelGeometryCache>,
    preset: Res<BenchmarkPreset>,
    characters: Query<&VoxelCount>,
) {
    let phase = match run.stage {
        Stage::Single if run.frame == preset.warmup() / 2 => "single",
        Stage::Playing if run.frame == preset.warmup() / 2 => "first_grid",
        Stage::Exit if run.exit.len() == preset.cycles() && run.frame == TRANSITION + 2 => {
            "last_single"
        }
        Stage::Enter if run.entry.len() == preset.cycles() && run.frame == TRANSITION + 2 => {
            "last_grid"
        }
        _ => return,
    };
    println!("{}", geometry_report(phase, &cache, characters.iter()));
}

fn geometry_report<'a>(
    phase: &str,
    cache: &VoxelGeometryCache,
    characters: impl Iterator<Item = &'a VoxelCount>,
) -> String {
    let scene_points: usize = characters.map(|count| count.0).sum();
    // Keep meshes_built for existing log readers. Billboard draws allocate no meshes.
    format!(
        "geometry_cache {phase} hits={} misses={} meshes_built=0 buffers_built={} entries={} payload_bytes={} scene_points={scene_points} cached_points={} shared_index_buffer_quads={} shared_index_buffer_bytes={}",
        cache.hits(),
        cache.misses(),
        cache.misses(),
        cache.len(),
        cache.payload_bytes(),
        cache.point_count(),
        cache.shared_index_buffer_capacity(),
        cache.shared_index_buffer_bytes(),
    )
}

#[derive(Default, Clone, Copy)]
enum Stage {
    #[default]
    Loading,
    Single,
    Playing,
    Paused,
    Enter,
    Exit,
}

#[derive(Resource, Default)]
struct Run {
    stage: Stage,
    frame: usize,
    previous: Option<Instant>,
    elapsed: Duration,
    playing_writes: usize,
    paused_writes: usize,
    first_entry: Duration,
    playing: Vec<Duration>,
    paused: Vec<Duration>,
    entry: Vec<Duration>,
    exit: Vec<Duration>,
}

impl Run {
    fn begin(&mut self, stage: Stage) {
        self.stage = stage;
        self.frame = 0;
        self.elapsed = Duration::ZERO;
    }

    #[expect(
        clippy::print_stdout,
        reason = "The benchmark emits workload metadata, cache diagnostics and timing CSV on stdout"
    )]
    fn report(&mut self, models: usize, sticks: bool, preset: BenchmarkPreset) {
        let warmup = preset.warmup();
        let frames = preset.frames();
        let cycles = preset.cycles();
        println!(
            "LAB BENCH | {models} models | {CLIP} | 800x600 | AutoNoVsync | preset={preset:?} | warmup={warmup} | \
             frames={frames} | cycles={cycles} | transition={TRANSITION} | settle={SETTLE} | sticks={sticks}"
        );
        println!(
            "material_writes frames={frames} playing={} paused={}",
            self.playing_writes, self.paused_writes
        );
        println!("scenario,samples,median_ms,p95_ms");
        let first_ms = self.first_entry.as_secs_f64() * 1000.;
        println!("first_entry_5_frames,1,{first_ms:.3},{first_ms:.3}");
        for (label, samples) in [
            ("playing", &mut self.playing),
            ("paused", &mut self.paused),
            ("entry_5_frames", &mut self.entry),
            ("exit_5_frames", &mut self.exit),
        ] {
            let (median, p95) = stats(samples);
            println!("{label},{},{median:.3},{p95:.3}", samples.len());
        }
    }
}

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub(super) enum Phase {
    #[default]
    Catalogue,
    SingleWarmup,
    PlayingWarmup,
    PausedWarmup,
    Playing,
    Paused,
    Transitions,
}

#[derive(Resource, Default, PartialEq, Eq, Clone, Copy)]
pub(super) struct BenchmarkProgress {
    pub phase: Phase,
    pub preset: BenchmarkPreset,
    pub current: usize,
    pub total: usize,
    pub updated: Duration,
}

impl BenchmarkProgress {
    fn refresh(&mut self, run: &Run, preset: BenchmarkPreset) {
        let warmup = preset.warmup();
        let (phase, current, total) = match run.stage {
            Stage::Loading => (Phase::Catalogue, 0, 0),
            Stage::Single => (Phase::SingleWarmup, run.frame, warmup),
            Stage::Playing if run.frame < warmup => (Phase::PlayingWarmup, run.frame, warmup),
            Stage::Paused if run.frame < warmup => (Phase::PausedWarmup, run.frame, warmup),
            Stage::Playing => (Phase::Playing, run.frame - warmup, preset.frames()),
            Stage::Paused => (Phase::Paused, run.frame - warmup, preset.frames()),
            Stage::Exit | Stage::Enter => {
                // An exit and the following entry form one cycle.
                let cycle = run.exit.len()
                    + usize::from(matches!(run.stage, Stage::Exit) && run.frame < TRANSITION);
                (Phase::Transitions, cycle, preset.cycles())
            }
        };
        if self.phase == phase
            && self.preset == preset
            && run.frame != 0
            && run.elapsed.saturating_sub(self.updated) < Duration::from_millis(100)
        {
            return;
        }
        *self = Self {
            phase,
            current,
            total,
            preset,
            updated: run.elapsed,
        };
    }
}

fn update_progress(
    run: Res<Run>,
    preset: Res<BenchmarkPreset>,
    mut progress: ResMut<BenchmarkProgress>,
) {
    let mut next = *progress;
    next.refresh(&run, *preset);
    progress.set_if_neq(next);
}

fn stats(samples: &mut [Duration]) -> (f64, f64) {
    samples.sort_unstable();
    let n = samples.len();
    let ms = |i: usize| samples[i].as_secs_f64() * 1000.;
    (
        ms((n - 1) / 2).midpoint(ms(n / 2)),
        ms((95 * n).div_ceil(100) - 1),
    )
}

#[expect(
    clippy::print_stdout,
    reason = "The benchmark emits workload metadata, cache diagnostics and timing CSV on stdout"
)]
fn check_catalogue(
    data: &CatalogSelection,
    package: Option<&ActivePackage>,
    loading: &CatalogLoading,
) -> Result<(), &'static str> {
    let count = data.catalog.models.len();
    let Some(animation) = data
        .catalog
        .animations
        .as_ref()
        .and_then(|h| data.animations.get(h))
    else {
        return Err("requires installed RWR models and animations (use --rwr-dir)");
    };
    if let Some(package) = package {
        println!("LAB BENCH {package} models={count} clip={CLIP}");
        if loading.rejected.total() > 0 {
            eprintln!("LAB BENCH {package}: {}", loading.rejected);
        }
    }
    validate_workload(animation)
}

fn drive(
    mut run: ResMut<Run>,
    (loading, package): (Res<CatalogLoading>, Option<Res<ActivePackage>>),
    data: CatalogSelection,
    (mode, viewer, preset): (
        Res<ViewerMode>,
        Res<super::AnimationViewer>,
        Res<BenchmarkPreset>,
    ),
    mut players: Query<&mut AnimationPlayer>,
    (keys, mut grid): (Res<ButtonInput<KeyCode>>, MessageWriter<super::ToggleGrid>),
    mut exit: MessageWriter<AppExit>,
) {
    let now = Instant::now();
    let dt = now - run.previous.replace(now).unwrap_or(now);
    run.frame += 1;
    run.elapsed += dt;
    let mut fail = |reason: &str| {
        error!("LAB BENCH aborted: {reason}");
        exit.write(AppExit::error());
    };
    if keys.get_just_pressed().next().is_some() {
        return fail("keyboard input during measurement");
    }
    let count = data.catalog.models.len();
    match run.stage {
        Stage::Loading => {
            if !loading.finished {
                if run.elapsed > Duration::from_mins(1) {
                    fail("catalogue loading timed out");
                }
                return;
            }
            if let Err(reason) = check_catalogue(&data, package.as_deref(), &loading) {
                return fail(reason);
            }
            let Ok(mut player) = players.single_mut() else {
                return fail("expected a single loaded character");
            };
            player.clip_name = CLIP.into();
            player.time = 0.;
            player.playing = true;
            run.playing.reserve(preset.frames());
            run.paused.reserve(preset.frames());
            run.begin(Stage::Single);
        }
        Stage::Single if run.frame == preset.warmup() => {
            grid.write(super::ToggleGrid);
            run.begin(Stage::Playing);
        }
        Stage::Single => {}
        Stage::Playing | Stage::Paused => {
            let playing = matches!(run.stage, Stage::Playing);
            // Match the warm entry window, including geometry creation on the first X.
            if playing && run.frame == TRANSITION {
                run.first_entry = run.elapsed;
            }
            if run.frame == preset.warmup() {
                if *mode != ViewerMode::StressTest
                    || players.iter().len() != count
                    || players
                        .iter()
                        .any(|p| p.clip_name != CLIP || p.playing != playing)
                {
                    fail("unexpected grid size or playback state");
                }
            } else if run.frame > preset.warmup() {
                if playing {
                    run.playing.push(dt);
                } else {
                    run.paused.push(dt);
                }
                if run.frame == preset.warmup() + preset.frames() {
                    if playing {
                        for mut player in &mut players {
                            player.playing = false;
                            player.time = 0.;
                        }
                        run.begin(Stage::Paused);
                    } else {
                        grid.write(super::ToggleGrid);
                        run.begin(Stage::Exit);
                    }
                }
            }
        }
        Stage::Enter | Stage::Exit => {
            let entering = matches!(run.stage, Stage::Enter);
            if run.frame == TRANSITION {
                let elapsed = run.elapsed;
                if (*mode == ViewerMode::StressTest) != entering
                    || players.iter().len() != if entering { count } else { 1 }
                {
                    return fail("grid toggle did not complete");
                }
                if entering {
                    run.entry.push(elapsed);
                } else {
                    run.exit.push(elapsed);
                }
            }
            if run.frame == TRANSITION + SETTLE {
                if run.entry.len() == preset.cycles() {
                    run.report(count, viewer.show_sticks, *preset);
                    exit.write(AppExit::Success);
                } else {
                    grid.write(super::ToggleGrid);
                    run.begin(if entering { Stage::Exit } else { Stage::Enter });
                }
            }
        }
    }
}

fn validate_workload(animation: &bevy_rwr_assets::VoxelAnimationAsset) -> Result<(), &'static str> {
    match animation
        .name_to_index
        .get(CLIP)
        .and_then(|&i| animation.clips.get(i))
    {
        None => Err("missing 'running' clip. Select a library with --animations-from"),
        Some(clip) if !clip.looped => Err("requires a looping 'running' clip"),
        Some(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_report_distinguishes_repeated_instances_from_cached_points() {
        let app = super::super::tests::embedded_viewer(App::new());
        let cache = app.world().resource::<VoxelGeometryCache>();
        let points = cache.point_count();
        assert!(points > 0);
        let instances = [VoxelCount(points); 2];
        let line = geometry_report("first_grid", cache, instances.iter());
        assert_eq!(
            line,
            format!(
                "geometry_cache first_grid hits=0 misses=1 meshes_built=0 buffers_built=1 entries=1 payload_bytes={} scene_points={} cached_points={points} shared_index_buffer_quads=0 shared_index_buffer_bytes=0",
                cache.payload_bytes(),
                points * 2
            )
        );
    }

    #[test]
    fn timed_runs_require_the_authored_looping_running_clip() {
        let mut animation =
            bevy_rwr_assets::parse_animation_asset(include_str!("../../assets/soldier.animations"))
                .unwrap();
        assert!(validate_workload(&animation).is_err());
        animation.name_to_index.insert(CLIP.into(), 0);
        animation.clips[0].looped = false;
        assert!(validate_workload(&animation).is_err());
        animation.clips[0].looped = true;
        assert!(validate_workload(&animation).is_ok());
    }

    #[test]
    fn quick_is_default_and_progress_switches_at_the_sampling_boundary() {
        assert_eq!(BenchmarkPreset::default(), BenchmarkPreset::Quick);
        for (preset, warmup, frames) in [
            (BenchmarkPreset::Quick, 30, 250),
            (BenchmarkPreset::Standard, 120, 500),
        ] {
            assert_eq!((preset.warmup(), preset.frames()), (warmup, frames));
            let mut run = Run::default();
            let mut hud = BenchmarkProgress::default();
            hud.refresh(&run, preset);
            assert_eq!((hud.phase, hud.preset), (Phase::Catalogue, preset));
            for (stage, warming, sampling) in [
                (Stage::Single, Phase::SingleWarmup, None),
                (Stage::Playing, Phase::PlayingWarmup, Some(Phase::Playing)),
                (Stage::Paused, Phase::PausedWarmup, Some(Phase::Paused)),
            ] {
                run.begin(stage);
                run.frame = warmup - 1;
                hud.refresh(&run, preset);
                assert_eq!(
                    (hud.phase, hud.current, hud.total),
                    (warming, warmup - 1, warmup)
                );
                let Some(phase) = sampling else { continue };
                run.frame = warmup;
                hud.refresh(&run, preset);
                assert_eq!((hud.phase, hud.current, hud.total), (phase, 0, frames));
                run.frame += 1;
                run.elapsed = Duration::from_millis(99);
                hud.refresh(&run, preset);
                assert_eq!(hud.current, 0);
                run.elapsed = Duration::from_millis(100);
                hud.refresh(&run, preset);
                assert_eq!(hud.current, 1);
            }
        }
    }

    #[test]
    fn hud_counts_each_exit_and_entry_pair_once() {
        for (preset, cycles) in [(BenchmarkPreset::Quick, 3), (BenchmarkPreset::Standard, 10)] {
            assert_eq!(preset.cycles(), cycles);
            let mut run = Run::default();
            let mut hud = BenchmarkProgress::default();
            for cycle in 1..=cycles {
                for stage in [Stage::Exit, Stage::Enter] {
                    run.begin(stage);
                    for frame in [0, TRANSITION, TRANSITION + SETTLE - 1] {
                        run.frame = frame;
                        run.elapsed = Duration::from_millis(frame as u64 * 25);
                        if frame == TRANSITION && matches!(stage, Stage::Exit) {
                            run.exit.push(run.elapsed);
                        }
                        hud.refresh(&run, preset);
                        assert_eq!(
                            (hud.phase, hud.current, hud.total),
                            (Phase::Transitions, cycle, cycles)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn median_and_nearest_rank_p95() {
        let mut samples: Vec<_> = (1..=20).rev().map(Duration::from_millis).collect();
        let (median, p95) = stats(&mut samples);
        assert!((median - 10.5).abs() < 1e-6);
        assert!((p95 - 19.).abs() < 1e-6);

        // With ten transition samples the nearest-rank P95 is the maximum.
        let (median, p95) = stats(&mut samples[..10]);
        assert!((median - 5.5).abs() < 1e-6);
        assert!((p95 - 10.).abs() < 1e-6);
    }
}
