//! Automated LAB BENCH run. Measure wall time between consecutive Update
//! boundaries, including renderer backpressure, without using the smoothed HUD.
use super::{
    ViewerMode, ViewerSet,
    catalog::{CatalogLoading, CatalogSelection},
};
use crate::{
    AnimationPlayer,
    plugins::voxel_anim::{SkinnedBillboardMaterial, VoxelGeometryCache},
};
use bevy::{prelude::*, winit::WinitSettings};
use std::time::{Duration, Instant};

const CLIP: &str = "running";
const WARMUP: usize = 120;
const FRAMES: usize = 750;
const CYCLES: usize = 10;
// Include deferred render work without claiming to measure presentation latency.
const TRANSITION: usize = 5;
const SETTLE: usize = 15;

/// Drives the viewer through a fixed workload, prints timings and exits.
/// Add after [`super::ViewerPlugin`] with an external RWR catalogue.
pub struct LabBenchPlugin;

/// Select a closer view of the centre of the grid for culling benchmarks.
#[derive(Resource)]
pub struct PartialGrid;

impl Plugin for LabBenchPlugin {
    fn build(&self, app: &mut App) {
        println!(
            "LAB BENCH partial_grid={}",
            app.world().contains_resource::<PartialGrid>()
        );
        app.insert_resource(WinitSettings::continuous())
            .init_resource::<Run>()
            .add_systems(Update, drive.before(ViewerSet::Mode))
            .add_systems(Last, (report_geometry, count_material_writes));
    }
}

// Asset events arrive in PostUpdate. Each frame's interval ends at the
// following Update, so include the frame that starts the first sample.
fn count_material_writes(
    mut events: MessageReader<AssetEvent<SkinnedBillboardMaterial>>,
    mut run: ResMut<Run>,
) {
    let writes = events
        .read()
        .filter(|event| matches!(event, AssetEvent::Modified { .. }))
        .count();
    if run.frame >= WARMUP {
        match run.stage {
            Stage::Playing => run.playing_writes += writes,
            Stage::Paused => run.paused_writes += writes,
            _ => {}
        }
    }
}

// Snapshot during settling frames so logging stays outside the timing windows.
fn report_geometry(run: Res<Run>, cache: Res<VoxelGeometryCache>) {
    let phase = match run.stage {
        Stage::Single if run.frame == WARMUP / 2 => "single",
        Stage::Playing if run.frame == WARMUP / 2 => "first_grid",
        Stage::Exit if run.exit.len() == CYCLES && run.frame == TRANSITION + 2 => "last_single",
        Stage::Enter if run.entry.len() == CYCLES && run.frame == TRANSITION + 2 => "last_grid",
        _ => return,
    };
    println!(
        "geometry_cache {phase} hits={} misses={} meshes_built={} buffers_built={} entries={} payload_bytes={}",
        cache.hits,
        cache.misses,
        cache.misses,
        cache.misses,
        cache.len(),
        cache.payload_bytes()
    );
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

    fn report(&mut self, models: usize, sticks: bool) {
        println!(
            "LAB BENCH | {models} models | {CLIP} | 800x600 | AutoNoVsync | warmup={WARMUP} | \
             frames={FRAMES} | cycles={CYCLES} | transition={TRANSITION} | settle={SETTLE} | sticks={sticks}"
        );
        println!(
            "material_writes frames={FRAMES} playing={} paused={}",
            self.playing_writes, self.paused_writes
        );
        println!("scenario,samples,median_ms,p95_ms");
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

fn stats(samples: &mut [Duration]) -> (f64, f64) {
    samples.sort_unstable();
    let n = samples.len();
    let ms = |i: usize| samples[i].as_secs_f64() * 1000.;
    (
        (ms((n - 1) / 2) + ms(n / 2)) / 2.,
        ms((95 * n).div_ceil(100) - 1),
    )
}

fn drive(
    mut run: ResMut<Run>,
    loading: Res<CatalogLoading>,
    data: CatalogSelection,
    (mode, viewer): (Res<ViewerMode>, Res<super::AnimationViewer>),
    mut players: Query<&mut AnimationPlayer>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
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
    // Synthetic presses have no OS key-up event.
    keys.reset(KeyCode::KeyX);
    let count = data.catalog.models.len();
    match run.stage {
        Stage::Loading => {
            if !loading.finished {
                if run.elapsed > Duration::from_secs(60) {
                    fail("catalogue loading timed out");
                }
                return;
            }
            let Some(animation) = data
                .catalog
                .animations
                .as_ref()
                .and_then(|h| data.animations.get(h))
            else {
                return fail("requires installed RWR models and animations (use --rwr-dir)");
            };
            if !animation
                .name_to_index
                .get(CLIP)
                .is_some_and(|&i| animation.clips[i].looped)
            {
                return fail("requires the looping running clip");
            }
            let Ok(mut player) = players.single_mut() else {
                return fail("expected a single loaded character");
            };
            player.clip_name = CLIP.into();
            player.time = 0.;
            player.playing = true;
            run.playing.reserve(FRAMES);
            run.paused.reserve(FRAMES);
            run.begin(Stage::Single);
        }
        Stage::Single if run.frame == WARMUP => {
            keys.press(KeyCode::KeyX);
            run.begin(Stage::Playing);
        }
        Stage::Single => {}
        Stage::Playing | Stage::Paused => {
            let playing = matches!(run.stage, Stage::Playing);
            if run.frame == WARMUP {
                if *mode != ViewerMode::StressTest
                    || players.iter().len() != count
                    || players
                        .iter()
                        .any(|p| p.clip_name != CLIP || p.playing != playing)
                {
                    fail("unexpected grid size or playback state");
                }
            } else if run.frame > WARMUP {
                if playing {
                    run.playing.push(dt);
                } else {
                    run.paused.push(dt);
                }
                if run.frame == WARMUP + FRAMES {
                    if playing {
                        for mut player in &mut players {
                            player.playing = false;
                            player.time = 0.;
                        }
                        run.begin(Stage::Paused);
                    } else {
                        keys.press(KeyCode::KeyX);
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
                if run.entry.len() == CYCLES {
                    run.report(count, viewer.show_sticks);
                    exit.write(AppExit::Success);
                } else {
                    keys.press(KeyCode::KeyX);
                    run.begin(if entering { Stage::Exit } else { Stage::Enter });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
