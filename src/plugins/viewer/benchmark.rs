//! Automated LAB BENCH run. Measure wall time between consecutive Update
//! boundaries, including renderer backpressure, without using the smoothed HUD.
mod renderer;
mod target;

use super::{ViewerMode, ViewerSet, catalog::CatalogSelection};
use bevy::{prelude::*, winit::WinitSettings};
use bevy_voxel_anim::{VoxelCount, VoxelGeometryCache, components::AnimationPlayer};
use gpu_benchmark::supervision::{self, Phase as TimingPhase};
use rwr_catalog::integration::{ActivePackage, CatalogLoading};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use target::{RenderProgress, Target};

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

impl LabBenchPlugin {
    /// Run the configured benchmark. Reject early exits even if the window
    /// manager requested a successful shutdown before the last sample.
    pub fn run(app: &mut App) -> AppExit {
        if app.get_sub_app(bevy::render::RenderApp).is_none() {
            eprintln!(
                "LAB BENCH requires a GPU renderer. Check the graphics driver and WGPU_BACKEND."
            );
            return AppExit::error();
        }
        let Some(run) = app.world().get_resource::<Run>() else {
            eprintln!("LAB BENCH plugin is missing");
            return AppExit::error();
        };
        let reported = run.reported.clone();
        let result = app.run();
        if result.is_success() && !reported.load(Ordering::Relaxed) {
            eprintln!("LAB BENCH exited before completing all samples");
            return AppExit::error();
        }
        result
    }
}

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
        if app.is_plugin_added::<bevy::winit::WinitPlugin>() {
            app.insert_resource(WinitSettings::continuous());
        }
        app.init_resource::<BenchmarkPreset>()
            .init_resource::<BenchmarkProgress>()
            .init_resource::<Run>()
            .add_systems(
                Update,
                (drive, update_progress).chain().before(ViewerSet::Mode),
            )
            .add_systems(Last, report_geometry);
        RenderProgress::register(app);
        renderer::register(app);
        if app.get_sub_app(bevy::render::RenderApp).is_some()
            && supervision::install_if_supervised(app)
        {
            app.add_systems(Last, timing_boundaries);
        }
    }
}

// Freeze the live grid for the first memory sample during warm-up, before
// any playing interval. Close the window only after the full report passed.
fn timing_boundaries(
    run: Res<Run>,
    preset: Res<BenchmarkPreset>,
    mut phase: ResMut<TimingPhase>,
    window: Option<ResMut<supervision::QueueWindow>>,
) {
    if let Some(mut window) = window {
        // drive() records the interval on the NEXT update. Drain on the last
        // measured render so that its wait is charged to the correct state.
        window.allow_overlap = matches!(run.stage, Stage::Playing | Stage::Paused)
            && (preset.warmup()..preset.warmup() + preset.frames() - 1).contains(&run.frame);
        if run.reported.load(Ordering::Relaxed) {
            for (state, intervals) in [("playing", &run.playing), ("paused", &run.paused)] {
                let total: Duration = intervals.iter().sum();
                eprintln!(
                    "LAB BENCH bounded {state} frames={} elapsed_us={}",
                    intervals.len(),
                    total.as_micros()
                );
            }
        }
    }
    if run.reported.load(Ordering::Relaxed) {
        *phase = TimingPhase::Finished;
    } else if matches!(run.stage, Stage::Playing) && run.frame == preset.warmup() / 2 {
        *phase = TimingPhase::Measuring;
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
    audit: renderer::Audit,
    render: RenderProgress,
    reported: Arc<AtomicBool>,
    stage: Stage,
    frame: usize,
    previous: Option<Instant>,
    elapsed: Duration,
    first_entry: Duration,
    playing: Vec<Duration>,
    paused: Vec<Duration>,
    entry: Vec<Duration>,
    exit: Vec<Duration>,
}

impl Run {
    // Check only at phase boundaries. The renderer can lag the main world
    // by a frame, so do not require lockstep updates.
    fn wait_for_renderer(&mut self, preset: BenchmarkPreset) -> Result<bool, &str> {
        if let Some(reason) = self.audit.failure.as_deref() {
            return Err(reason);
        }
        if matches!(self.stage, Stage::Single | Stage::Playing | Stage::Paused)
            && self.frame == preset.warmup()
            && !self.audit.ready
        {
            if self.elapsed >= Duration::from_secs(30) {
                return Err("requested voxel path was not ready within 30 seconds");
            }
            self.frame -= 1;
            return Ok(true);
        }
        Ok(false)
    }

    fn tick(&mut self, now: Instant) -> Duration {
        let dt = now - self.previous.replace(now).unwrap_or(now);
        self.frame += 1;
        self.elapsed += dt;
        dt
    }

    fn stalled(&mut self, preset: BenchmarkPreset) -> bool {
        let boundary = match self.stage {
            Stage::Loading => false,
            Stage::Single => self.frame == preset.warmup(),
            Stage::Playing | Stage::Paused => self.frame == preset.warmup() + preset.frames(),
            Stage::Enter | Stage::Exit => self.frame == TRANSITION + SETTLE,
        };
        boundary && !self.render.advanced()
    }

    fn complete(&self, preset: BenchmarkPreset) -> bool {
        !self.first_entry.is_zero()
            && self.playing.len() == preset.frames()
            && self.paused.len() == preset.frames()
            && self.entry.len() == preset.cycles()
            && self.exit.len() == preset.cycles()
    }

    fn start(&mut self, player: &mut AnimationPlayer, preset: BenchmarkPreset) {
        player.clip_name = CLIP.into();
        player.time = 0.;
        player.playing = true;
        self.playing.reserve(preset.frames());
        self.paused.reserve(preset.frames());
        self.begin(Stage::Single);
    }

    fn begin(&mut self, stage: Stage) {
        self.audit.ready = false;
        self.stage = stage;
        self.frame = 0;
        self.elapsed = Duration::ZERO;
    }

    #[expect(
        clippy::print_stdout,
        reason = "The benchmark emits workload metadata, cache diagnostics and timing CSV on stdout"
    )]
    fn report(
        &mut self,
        models: usize,
        sticks: bool,
        preset: BenchmarkPreset,
        target: &Target,
    ) -> Result<(), &'static str> {
        if !self.complete(preset) {
            return Err("incomplete timing samples");
        }
        self.audit.report(preset)?;
        let display = target.report()?;
        let warmup = preset.warmup();
        let frames = preset.frames();
        let cycles = preset.cycles();
        println!(
            "LAB BENCH | {models} models | {CLIP} | {display} | preset={preset:?} | warmup={warmup} | \
             frames={frames} | cycles={cycles} | transition={TRANSITION} | settle={SETTLE} | sticks={sticks}"
        );
        println!("voxel_bindings mode=custom material_assets=0");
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
        self.reported.store(true, Ordering::Relaxed);
        Ok(())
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
    (mode, viewer, preset, target): (
        Res<ViewerMode>,
        Res<super::AnimationViewer>,
        Res<BenchmarkPreset>,
        Target,
    ),
    mut players: Query<&mut AnimationPlayer>,
    (keys, mut grid): (Res<ButtonInput<KeyCode>>, MessageWriter<super::ToggleGrid>),
    mut exit: MessageWriter<AppExit>,
) {
    let dt = run.tick(Instant::now());
    let mut fail = |reason: &str| {
        eprintln!("LAB BENCH aborted: {reason}");
        exit.write(AppExit::error());
    };
    if keys.get_just_pressed().next().is_some() {
        return fail("keyboard input during measurement");
    }
    let count = data.catalog.models.len();
    match run.wait_for_renderer(*preset) {
        Err(reason) => return fail(reason),
        Ok(true) => return,
        Ok(false) => {}
    }
    if run.stalled(*preset) {
        return fail("rendering stalled or no camera target reached the renderer");
    }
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
            run.start(&mut player, *preset);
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
                    if let Err(reason) = run.report(count, viewer.show_sticks, *preset, &target) {
                        return fail(reason);
                    }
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
    fn queue_drains_on_last_render_before_each_state_change() {
        let mut app = App::new();
        app.init_resource::<TimingPhase>()
            .init_resource::<supervision::QueueWindow>()
            .init_resource::<Run>()
            .init_resource::<BenchmarkPreset>()
            .add_systems(Last, timing_boundaries);
        for preset in [BenchmarkPreset::Quick, BenchmarkPreset::Standard] {
            app.insert_resource(preset);
            let start = preset.warmup();
            let last = start + preset.frames() - 1;
            for stage in [Stage::Playing, Stage::Paused, Stage::Enter, Stage::Exit] {
                let measured = matches!(stage, Stage::Playing | Stage::Paused);
                for (frame, overlap) in [
                    (start - 1, false),
                    (start, measured),
                    (last - 1, measured),
                    (last, false),
                ] {
                    let mut run = app.world_mut().resource_mut::<Run>();
                    run.stage = stage;
                    run.frame = frame;
                    app.update();
                    assert_eq!(
                        app.world()
                            .resource::<supervision::QueueWindow>()
                            .allow_overlap,
                        overlap
                    );
                }
            }
        }
    }

    #[test]
    fn supervisor_tracks_the_grid_until_report_validation() {
        let mut app = App::new();
        app.init_resource::<TimingPhase>()
            .init_resource::<Run>()
            .init_resource::<BenchmarkPreset>()
            .add_systems(Last, timing_boundaries);
        let mut run = app.world_mut().resource_mut::<Run>();
        run.stage = Stage::Playing;
        run.frame = BenchmarkPreset::Quick.warmup() / 2 - 1;
        app.update();
        assert_eq!(*app.world().resource::<TimingPhase>(), TimingPhase::Warmup);
        app.world_mut().resource_mut::<Run>().frame += 1;
        app.update();
        app.world_mut().resource_mut::<Run>().begin(Stage::Enter);
        app.update();
        assert_eq!(
            *app.world().resource::<TimingPhase>(),
            TimingPhase::Measuring
        );
        app.world()
            .resource::<Run>()
            .reported
            .store(true, Ordering::Relaxed);
        app.update();
        assert_eq!(
            *app.world().resource::<TimingPhase>(),
            TimingPhase::Finished
        );
    }

    #[test]
    fn missing_renderer_and_early_success_are_both_failures() {
        let mut app = App::new();
        app.add_plugins(LabBenchPlugin);
        assert!(!app.world().contains_resource::<WinitSettings>());
        assert_eq!(LabBenchPlugin::run(&mut app), AppExit::error());

        app.insert_sub_app(bevy::render::RenderApp, bevy::app::SubApp::new());
        app.set_runner(|_| AppExit::Success);
        assert_eq!(LabBenchPlugin::run(&mut app), AppExit::error());
    }

    #[test]
    fn readiness_timeout_does_not_restart_with_warmup() {
        let mut run = Run {
            stage: Stage::Single,
            frame: BenchmarkPreset::Quick.warmup(),
            ..default()
        };
        assert!(run.wait_for_renderer(BenchmarkPreset::Quick).unwrap());
        run.frame += 1;
        run.elapsed = Duration::from_secs(30);
        assert!(run.wait_for_renderer(BenchmarkPreset::Quick).is_err());
    }

    #[test]
    fn an_interrupted_run_cannot_publish_timings() {
        for preset in [BenchmarkPreset::Quick, BenchmarkPreset::Standard] {
            let interval = Duration::from_millis(1);
            let mut run = Run {
                first_entry: interval,
                playing: vec![interval; preset.frames()],
                paused: vec![interval; preset.frames()],
                entry: vec![interval; preset.cycles()],
                exit: vec![interval; preset.cycles()],
                ..default()
            };
            assert!(run.complete(preset));
            run.exit.pop();
            assert!(!run.complete(preset));
            run.exit.push(interval);
            run.paused.pop();
            assert!(!run.complete(preset));
        }
    }

    #[test]
    fn a_stalled_renderer_fails_at_the_phase_boundary() {
        let preset = BenchmarkPreset::Quick;
        let mut run = Run::default();
        for (stage, frames) in [
            (Stage::Single, preset.warmup()),
            (Stage::Playing, preset.warmup() + preset.frames()),
            (Stage::Paused, preset.warmup() + preset.frames()),
            (Stage::Exit, TRANSITION + SETTLE),
            (Stage::Enter, TRANSITION + SETTLE),
        ] {
            run.begin(stage);
            run.frame = frames - 1;
            assert!(!run.stalled(preset));
            run.frame = frames;
            assert!(run.stalled(preset));
        }
    }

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
