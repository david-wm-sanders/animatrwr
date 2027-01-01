//! One headless sweep per process. See sweep.py for matched runs and reports.
#[path = "../fixture.rs"]
mod fixture;
use animatrwr::{
    ViewerPlugin,
    plugins::viewer::{AnimationViewer, ToggleGrid, ViewerStartup},
};
use bevy::{
    app::ScheduleRunnerPlugin,
    diagnostic::DiagnosticsStore,
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp,
        diagnostic::{DiagnosticsRecorder, RecordDiagnostics, RenderDiagnosticsPlugin},
        render_resource::{Buffer, BufferInitDescriptor, BufferUsages},
        renderer::{PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems},
    },
};
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};
use bevy_voxel_anim::{
    VoxelAnimSet, VoxelFallback, VoxelIndirectSupport, VoxelPath, VoxelRenderPreferences,
    VoxelRenderStatus,
    components::AnimationPlayer,
    diagnostics::VisibilitySweep,
    diagnostics::{VisibilityDiagnostics, VisibilityMode, VisibilityReading},
};
use clap::{Parser, ValueEnum};
use rwr_catalog::integration::{CatalogLoading, LoadedCatalog, try_configure_rwr_source};
use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

const COWBOY: &str = "soldier_cowboy_pink";
const STEP: usize = 16;
const START: usize = 80;

#[derive(ValueEnum, Clone, Copy, PartialEq)]
enum Mode {
    Frames,
    Gpu,
    Counts,
}

#[derive(Parser, Resource)]
struct Options {
    /// Zero selects Medium indirect. Positive limits select High.
    #[arg(long, value_parser=clap::value_parser!(u8).range(0..=127))]
    cutoff: u8,
    #[arg(long, value_enum)]
    mode: Mode,
    #[arg(long, default_value_t=60, value_parser=clap::value_parser!(u16).range(1..=500))]
    samples: u16,
    #[arg(long)]
    large: bool,
    /// Advance both grid scenes at a fixed 60 Hz. The cowboy remains paused.
    #[arg(long)]
    playing: bool,
    /// Measure asynchronous HUD sampling separately, without UI layout.
    #[arg(long)]
    live: bool,
    #[arg(long, value_delimiter = ',', required = true)]
    distances: Vec<u16>,
    /// Fresh CSV file. Its parent must exist.
    output: PathBuf,
}

#[derive(Resource, Default, Clone, Copy)]
struct Tag(u32);

#[derive(Resource)]
struct Sweep {
    start: Instant,
    previous: Instant,
    frame: usize,
    point: usize,
    id: u32,
    last_report: u64,
    rows: String,
}

fn main() -> Result<AppExit, Box<dyn std::error::Error>> {
    let opts = Options::parse();
    if opts.distances.contains(&0)
        || opts.distances.len() > 128
        || (opts.mode == Mode::Counts && opts.cutoff == 0)
    {
        return Err("Use 1–128 positive distances and a nonzero cutoff for counts".into());
    }
    let mut output = std::fs::File::create_new(&opts.output)?;
    let mut app = App::new();
    let root = std::env::var_os("RWR_DIR").map(PathBuf::from);
    try_configure_rwr_source(&mut app, root.as_deref())?;
    let size = if opts.large {
        UVec2::new(1920, 1080)
    } else {
        UVec2::new(800, 600)
    };
    app.insert_resource(if opts.cutoff == 0 {
        VoxelRenderPreferences::new(VoxelPath::ComputeIndirect, VoxelFallback::RequireRequested)
    } else {
        VoxelRenderPreferences::compacted()
    })
    .insert_resource(ViewerStartup {
        model: Some(COWBOY.into()),
        animation: Some("running".into()),
        time: 0.35,
        paused: true,
    })
    .insert_resource(AnimationViewer {
        show_ui: false,
        show_sticks: false,
    });
    ViewerPlugin::install_offscreen(&mut app, size, ScheduleRunnerPlugin::default());
    if opts.playing {
        assert!(
            opts.mode != Mode::Counts,
            "count runs require a stationary scene"
        );
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_secs_f64(1. / 60.),
        ));
    }
    if opts.live {
        if opts.cutoff == 0 || opts.mode != Mode::Frames {
            return Err("--live needs a nonzero cutoff and --mode frames".into());
        }
        app.world_mut().resource_mut::<VisibilityDiagnostics>().mode = VisibilityMode::Counts;
    }
    // There is no swapchain to limit queued work. Without this fence a slow
    // close-up can still be rendering when the host reaches the next grid.
    // Use the same single-flight policy for every path and measurement mode.
    if !gpu_benchmark::supervision::install_if_supervised(&mut app) {
        gpu_benchmark::install(&mut app, false);
    }
    app.sub_app_mut(RenderApp).insert_resource(VisibilitySweep {
        cutoff_px: opts.cutoff,
        count_work: opts.mode == Mode::Counts,
    });
    if opts.mode != Mode::Frames {
        app.add_plugins(RenderDiagnosticsPlugin)
            .add_systems(Last, collect);
        app.sub_app_mut(RenderApp)
            .init_resource::<Tag>()
            .add_systems(
                ExtractSchedule,
                |source: Extract<Res<Tag>>, mut dest: ResMut<Tag>| *dest = **source,
            )
            .add_systems(RenderGraph, tag.before(RenderGraphSystems::Begin));
    }
    let start = Instant::now();
    app.insert_resource(opts)
        .init_resource::<Tag>()
        .insert_resource(Sweep {
            start,
            previous: start,
            frame: 0,
            point: 0,
            id: 0,
            last_report: 0,
            rows: String::from("id,metric,value\n"),
        })
        .add_systems(Update, drive.after(VoxelAnimSet::Animate))
        .add_systems(
            Last,
            move |exit: MessageReader<AppExit>, sweep: Res<Sweep>| {
                if !exit.is_empty() {
                    assert!(output.write_all(sweep.rows.as_bytes()).is_ok());
                }
            },
        );
    Ok(app.run())
}

// Record a source-frame marker through the same asynchronous readback as
// the GPU timestamps. Diagnostics can arrive several camera steps later.
fn tag(
    source: Res<Tag>,
    device: Res<RenderDevice>,
    recorder: Res<DiagnosticsRecorder>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut ids: Local<Option<Buffer>>,
) {
    let ids = ids.get_or_insert_with(|| {
        device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("Sweep frame tags"),
            usage: BufferUsages::COPY_SRC,
            contents: &(0..65536u32).flat_map(u32::to_le_bytes).collect::<Vec<_>>(),
        })
    });
    let offset = u64::from(source.0) * 4;
    let mut enc = device.create_command_encoder(&default());
    recorder.record_u32(&mut enc, &ids.slice(offset..offset + 4), "sweep_id");
    pending.push_encoder(enc, "Sweep frame tag");
}

fn collect(store: Res<DiagnosticsStore>, mut sweep: ResMut<Sweep>, mut last: Local<u32>) {
    use std::fmt::Write;
    let Some(tag) = store
        .iter()
        .find(|d| d.path().as_str() == "render/sweep_id")
        .and_then(|d| d.measurement())
    else {
        return;
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Source tags are exact u16 values"
    )]
    let id = tag.value as u32;
    if id == 0 || id == *last {
        return;
    }
    *last = id;
    for d in store.iter() {
        let path = d.path().as_str();
        if !path.starts_with("render/") {
            continue;
        }
        let Some(m) = d.measurement().filter(|m| m.time == tag.time) else {
            continue;
        };
        if let Some(prefix) = path.strip_suffix("/elapsed_gpu") {
            if let Some(key) = prefix.rsplit('/').next() {
                let _ = writeln!(sweep.rows, "{id},{key},{}", m.value * 1000.);
            }
        } else if let Some(key) = path.strip_prefix("render/").filter(|k| !k.contains('/')) {
            let _ = writeln!(sweep.rows, "{id},{key},{}", m.value);
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Scene<'w, 's> {
    loading: Res<'w, CatalogLoading>,
    catalog: Res<'w, LoadedCatalog>,
    models: Res<'w, Assets<VoxelModelAsset>>,
    clips: Res<'w, Assets<VoxelAnimationAsset>>,
    players: Query<'w, 's, &'static mut AnimationPlayer>,
    camera: Single<'w, 's, (Entity, &'static mut Transform, &'static Msaa), With<Camera3d>>,
    status: Res<'w, VoxelRenderStatus>,
    live: Option<Res<'w, VisibilityDiagnostics>>,
    fades: Query<'w, 's, (), With<bevy_voxel_anim::VoxelCameraFade>>,
    glows: Query<'w, 's, (), With<bevy_voxel_anim::VoxelSelectionGlow>>,
}

fn verify(scene: &Scene, opts: &Options, sweep: &mut Sweep, warm: usize) {
    let index = sweep.point;
    let n = opts.distances.len();
    let grid_size = scene.catalog.models.len();
    let (entity, _, msaa) = &*scene.camera;
    let report = scene.status.view(*entity);
    assert!(!scene.fades.contains(*entity) && scene.glows.is_empty());
    assert!(
        report.is_some_and(|r| r.frame > sweep.last_report
            && r.matches_request()
            && r.indirect_support == VoxelIndirectSupport::Native
            && r.expected > 0
            && (index >= n || r.expected == 1)
            && (index != n || r.expected == grid_size)
            && (index != n + 1 || (2..grid_size).contains(&r.expected))
            && r.indirect > 0
            && (opts.cutoff == 0 || scene.status.standard(*entity))
            && r.compacted == if opts.cutoff == 0 { 0 } else { r.indirect }),
        "Unexpected path {report:?} at {index}"
    );
    if let Some(report) = report {
        sweep.last_report = report.frame;
    }
    if sweep.frame == warm {
        assert_eq!(**msaa, Msaa::Sample4);
        assert_eq!(
            scene.players.iter().count(),
            if index < n { 1 } else { grid_size }
        );
        assert!(
            scene
                .players
                .iter()
                .all(|p| p.playing == (index >= n && opts.playing)
                    && p.clip_name == "running"
                    && (!p.playing || (p.time - 0.35).abs() > f32::EPSILON))
        );
    }
}
fn drive(
    opts: Res<Options>,
    mut timing: Option<ResMut<gpu_benchmark::supervision::Phase>>,
    mut sweep: ResMut<Sweep>,
    mut tag: ResMut<Tag>,
    mut scene: Scene,
    mut grid: MessageWriter<ToggleGrid>,
    mut exit: MessageWriter<AppExit>,
) {
    use std::fmt::Write;
    assert!(
        sweep.start.elapsed() < Duration::from_mins(4),
        "Sweep timed out"
    );
    if !scene.loading.finished {
        return;
    }
    tag.0 = 0;
    let index = sweep.point;
    let n = opts.distances.len();
    // Asynchronous pipeline compilation can outlast the whole DX12 warm-up.
    // Start the clock only once Standard is ready. Never wait out a fallback
    // or retry a sample during measurement.
    if index == 0 && sweep.frame == 0 && opts.cutoff != 0 && !scene.status.standard(scene.camera.0)
    {
        return;
    }
    if index == 0
        && sweep.frame == START / 2
        && let Some(phase) = timing.as_deref_mut()
    {
        *phase = gpu_benchmark::supervision::Phase::Measuring;
    }
    if index == n + 2 {
        // Drain outstanding GPU diagnostics before writing the file.
        sweep.frame += 1;
        if sweep.frame == 16 {
            if let Some(mut phase) = timing {
                *phase = gpu_benchmark::supervision::Phase::Finished;
            }
            exit.write(AppExit::Success);
        }
        return;
    }
    let warm = if index == 0 || index == n {
        START
    } else {
        STEP
    };
    let distance = opts.distances.get(index).copied().unwrap_or_default();
    let (centre, offset) = if index < n {
        (Vec3::Y * 29., Vec3::Z * f32::from(distance))
    } else {
        let scale = if index == n { 1. } else { 0.3 };
        (
            Vec3::Y * 27.5,
            Vec3::new(0.65, 0.8, 0.65) * (1933.75 * scale),
        )
    };
    if index == 0 && sweep.frame == STEP {
        let recorded = fixture::record(
            &opts.output.with_extension("tsv"),
            &scene.catalog,
            &scene.models,
            &scene.clips,
        );
        assert!(recorded.is_ok(), "Roster capture failed: {recorded:?}");
    }
    if index >= n && sweep.frame == warm - 8 {
        for mut player in &mut scene.players {
            player.playing = opts.playing;
            player.time = 0.35;
        }
    }
    let transform = &mut scene.camera.1;
    let desired = Transform::from_translation(centre + offset).looking_at(centre, Vec3::Y);
    transform.set_if_neq(desired);
    let now = Instant::now();
    if sweep.frame >= warm {
        verify(&scene, &opts, &mut sweep, warm);
        sweep.id += 1;
        let id = sweep.id;
        tag.0 = id;
        let us = now.duration_since(sweep.previous).as_secs_f64() * 1e6;
        let _ = writeln!(sweep.rows, "{id},case,{index}\n{id},interval,{us}");
        if opts.live
            && let Some(VisibilityReading::Sample {
                submitted,
                retained,
            }) = scene.live.as_ref().map(|d| d.reading)
        {
            let _ = writeln!(
                sweep.rows,
                "{id},live_submitted,{submitted}\n{id},live_retained,{retained}"
            );
        }
    }
    sweep.previous = now;
    sweep.frame += 1;
    if sweep.frame == warm + usize::from(opts.samples) {
        sweep.point += 1;
        sweep.frame = 0;
        if sweep.point == n {
            grid.write(ToggleGrid);
        }
    }
}
