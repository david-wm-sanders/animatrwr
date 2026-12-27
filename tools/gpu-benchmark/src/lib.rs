//! Bounded GPU benchmark support. Only install in a synchronous benchmark app.
//! Workloads own readiness, measurement windows and result validation. The
//! launcher supplies peak and resize estimates to the external supervisor.
pub mod supervision;
pub mod timestamps;

use bevy::{
    diagnostic::FrameCount,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        diagnostic::{DiagnosticsRecorder, RecordDiagnostics},
        render_resource::{Buffer, BufferDescriptor, BufferUsages, PollType},
        renderer::{
            PendingCommandBuffers, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue,
        },
    },
};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);
pub const TAG: &str = "render/benchmark_frame";

#[derive(Resource, Debug, Default)]
struct Frames {
    attempted: u32,
    submitted: u32,
    completed: u32,
    timeouts: u32,
    // At most one unresolved frame can cross an update boundary.
    pending: Option<PollType>,
    peak_depth: u32,
    oldest_waits: u32,
    drains: u32,
    oldest_time: Duration,
    drain_time: Duration,
    serial_wait: Duration,
}

impl Frames {
    fn begin(&mut self, id: u32) {
        assert_eq!(
            self.attempted,
            self.completed + u32::from(self.pending.is_some()),
            "undrained frame: {self:?}"
        );
        assert_eq!(self.timeouts, 0, "previous wait failed");
        assert_eq!(id, self.attempted + 1, "skipped render update: {self:?}");
        self.attempted = id;
    }

    fn submit(&mut self, id: u32) {
        assert_eq!(id, self.attempted);
        assert_eq!(id, self.submitted + 1);
        self.submitted = id;
    }

    fn finish(
        &mut self,
        marker: Option<PollType>,
        mut wait: impl FnMut(PollType) -> bool,
    ) -> std::io::Result<()> {
        assert_eq!(
            self.submitted, self.attempted,
            "missing submission: {self:?}"
        );
        let depth = self.submitted - self.completed;
        assert_eq!(depth, 1 + u32::from(self.pending.is_some()));
        self.peak_depth = self.peak_depth.max(depth);
        if let Some(oldest) = self.pending.take() {
            let start = Instant::now();
            self.wait_one(wait(oldest))?;
            self.oldest_time += start.elapsed();
            self.oldest_waits += 1;
        }
        if marker.is_some() {
            self.pending = marker;
        } else if depth == 2 {
            // Include the tail in this window, before the workload changes.
            let start = Instant::now();
            self.wait_one(wait(readback_wait()))?;
            self.drain_time += start.elapsed();
            self.drains += 1;
        } else {
            let start = Instant::now();
            self.wait_one(wait(readback_wait()))?;
            self.serial_wait = start.elapsed();
        }
        Ok(())
    }

    fn wait_one(&mut self, finished: bool) -> std::io::Result<()> {
        if !finished {
            self.timeouts += 1;
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("GPU completion failed or timed out: {self:?}"),
            ));
        }
        self.completed += 1;
        Ok(())
    }
}

/// Pace every update, including setup, resize and teardown. Profiling requires
/// Bevy's render diagnostics plugin. Register before the first update.
pub fn install(app: &mut App, profile: bool) {
    install_with_wait(app, profile, complete);
}

fn install_with_wait<M>(
    app: &mut App,
    profile: bool,
    wait: impl IntoScheduleConfigs<bevy::ecs::system::ScheduleSystem, M>,
) {
    let render = app.sub_app_mut(RenderApp);
    render
        .init_resource::<Frames>()
        .add_systems(ExtractSchedule, begin)
        .add_systems(RenderGraph, submitted.after(RenderGraphSystems::Submit))
        // Bevy submits a final screenshot/readback encoder after RenderGraph.
        // Explicitly order against Render. Bevy's weak ordering through
        // intervening cleanup sets alone cannot guarantee this dependency.
        .add_systems(
            Render,
            wait.after(RenderSystems::Render)
                .after(RenderSystems::PostCleanup),
        );
    if profile {
        render.add_systems(RenderGraph, tag.before(RenderGraphSystems::Render));
    }
}

fn begin(id: Extract<Res<FrameCount>>, mut frames: ResMut<Frames>) {
    frames.begin(id.0);
}

// record_u32 travels in the same diagnostics batch as the GPU spans. The
// main world's current frame number is already ahead when that batch arrives.
fn tag(
    frames: Res<Frames>,
    device: Res<RenderDevice>,
    recorder: Res<DiagnosticsRecorder>,
    mut pending: ResMut<PendingCommandBuffers>,
    queue: Res<RenderQueue>,
    mut source: Local<Option<Buffer>>,
) {
    let buffer = source.get_or_insert_with(|| {
        device.create_buffer(&BufferDescriptor {
            label: Some("benchmark frame number"),
            size: 4,
            usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    queue.write_buffer(buffer, 0, &frames.attempted.to_le_bytes());
    let mut encoder = device.create_command_encoder(&default());
    recorder.record_u32(&mut encoder, &buffer.slice(..), "benchmark_frame");
    pending.push_encoder(encoder, "benchmark_frame");
}

/// The current source frame for workload-specific pass assertions.
pub fn attempted(world: &World) -> u32 {
    world.resource::<Frames>().attempted
}

fn submitted(mut frames: ResMut<Frames>, pending: Res<PendingCommandBuffers>) {
    assert!(
        pending.is_empty(),
        "render graph did not submit all encoders"
    );
    let id = frames.attempted;
    frames.submit(id);
}

fn complete(
    mut frames: ResMut<Frames>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    window: Option<Res<supervision::QueueWindow>>,
    guard: Option<ResMut<supervision::Guard>>,
    phase: Option<Res<supervision::Phase>>,
) -> Result {
    // Bevy discards the submission indices. An empty submission after the
    // final encoder gives us a fence for this frame without waiting for its
    // successor. Serial frames and the last frame need no extra submission.
    let marker = window
        .is_some_and(|w| w.allow_overlap)
        .then(|| PollType::Wait {
            submission_index: Some(queue.submit([])),
            timeout: Some(WAIT),
        });
    frames.finish(marker, |target| {
        device
            .poll(target)
            .is_ok_and(|status| status.wait_finished())
    })?;
    if let Some(mut guard) = guard {
        if phase.as_deref() == Some(&supervision::Phase::Finished) && frames.peak_depth == 2 {
            guard.queue_summary(&frames)?;
        }
        guard.observe(frames.completed, phase.as_deref().copied())?;
    }
    Ok(())
}

/// Time spent polling for the last serial frame, including completion callbacks.
/// Read after an update. Never attribute a two-frame window to one frame.
pub fn serial_wait(app: &App) -> Duration {
    let frames = app.sub_app(RenderApp).world().resource::<Frames>();
    assert_eq!(frames.peak_depth, 1);
    assert_eq!(frames.submitted, frames.completed);
    frames.serial_wait
}

pub fn completed(app: &App) -> u32 {
    let frames = app.sub_app(RenderApp).world().resource::<Frames>();
    assert_eq!(
        frames.completed,
        app.world().resource::<FrameCount>().0,
        "{frames:?}"
    );
    frames.completed
}

pub fn summary(app: &mut App, label: &str) -> std::io::Result<()> {
    let world = app.sub_app_mut(RenderApp).world_mut();
    let frames = world.resource::<Frames>();
    eprintln!("serial,{label},cumulative,{frames:?}");
    let id = frames.completed;
    if let Some(mut guard) = world.get_resource_mut::<supervision::Guard>() {
        guard.progress(id, true)?;
    }
    Ok(())
}

/// Use after a separate staging copy, which the preceding frame wait cannot cover.
pub fn readback_wait() -> PollType {
    PollType::Wait {
        submission_index: None,
        timeout: Some(WAIT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        diagnostic::FrameCountPlugin, ecs::schedule::ScheduleLabel,
        extract::extract_plugin::ExtractPlugin,
    };

    #[test]
    fn synchronous_app_drains_each_update_including_resize() {
        // Real extraction, graph and cleanup schedules. Replace only the
        // native device wait and the commands a camera would have submitted.
        let mut app = App::new();
        app.add_plugins((
            FrameCountPlugin,
            ExtractPlugin::<RenderApp>::new(
                |_, _| {},
                Render::base_schedule,
                Render.intern(),
                RenderSystems::ExtractCommands.intern(),
                RenderSystems::PostCleanup.intern(),
            ),
        ));
        let render = app.sub_app_mut(RenderApp);
        render.update_schedule = Some(Render.intern());
        render
            .init_resource::<PendingCommandBuffers>()
            .add_schedule(RenderGraph::base_schedule())
            .add_systems(
                Render,
                (|world: &mut World| world.run_schedule(RenderGraph)).in_set(RenderSystems::Render),
            );
        // As in RenderPlugin, install the base graph before registering hooks.
        install_with_wait(&mut app, false, |mut frames: ResMut<Frames>| {
            frames.finish(None, |_| true).unwrap();
        });
        app.init_resource::<Assets<Image>>();
        let camera = app.world_mut().spawn_empty().id();
        for size in [256, 512] {
            let target = Image::new_target_texture(
                size,
                size,
                bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                None,
            );
            let handle = app.world_mut().resource_mut::<Assets<Image>>().add(target);
            app.world_mut()
                .entity_mut(camera)
                .insert(bevy::camera::RenderTarget::Image(handle.into()));
            for _ in 0..10 {
                app.update();
            }
        }
        assert_eq!(completed(&app), 20);
    }

    #[test]
    fn slow_completion_drains_before_resize_and_next_case() {
        let mut frames = Frames::default();
        let mut pending = Vec::new();
        let mut ticks = 0;
        for size in [256, 512] {
            assert!(
                pending.is_empty(),
                "resize while the previous target is live"
            );
            for _ in 0..3 {
                let id = frames.attempted + 1;
                frames.begin(id);
                pending.push((id, size));
                frames.submit(id);
                frames
                    .finish(None, |target| {
                        assert!(matches!(
                            target,
                            PollType::Wait {
                                submission_index: None,
                                timeout: Some(WAIT)
                            }
                        ));
                        ticks += 3;
                        assert_eq!(pending.len(), 1);
                        pending.pop() == Some((id, size))
                    })
                    .unwrap();
            }
        }
        assert_eq!(ticks, 18);
        assert_eq!(
            (frames.attempted, frames.submitted, frames.completed),
            (6, 6, 6)
        );
    }

    #[test]
    fn two_frame_windows_wait_oldest_then_drain_before_switching() {
        let mut frames = Frames::default();
        let mut waits = Vec::new();
        for id in 1..=8 {
            frames.begin(id);
            frames.submit(id);
            // Use Poll as a stand-in for an indexed fence in this CPU test.
            let defer = matches!(id, 2 | 3 | 6 | 7);
            frames
                .finish(defer.then_some(PollType::Poll), |target| {
                    waits.push((id, matches!(target, PollType::Poll)));
                    true
                })
                .unwrap();
            assert_eq!(frames.completed, id - u32::from(defer));
        }
        assert_eq!(
            waits,
            [
                (1, false),
                (3, true),
                (4, true),
                (4, false),
                (5, false),
                (7, true),
                (8, true),
                (8, false)
            ]
        );
        assert_eq!(
            (frames.peak_depth, frames.oldest_waits, frames.drains),
            (2, 4, 2)
        );
    }

    #[test]
    fn failed_wait_never_advances_past_the_last_completed_frame() {
        for fail_at in [1, 2] {
            let mut frames = Frames::default();
            frames.begin(1);
            frames.submit(1);
            frames
                .finish(Some(PollType::Poll), |_| unreachable!())
                .unwrap();
            frames.begin(2);
            frames.submit(2);
            let mut calls = 0;
            let error = frames
                .finish(None, |_| {
                    calls += 1;
                    calls != fail_at
                })
                .unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
            assert_eq!(frames.completed, fail_at - 1);
            assert_eq!(frames.timeouts, 1);
            assert_eq!(frames.drains, 0);
        }
    }

    #[test]
    #[should_panic(expected = "undrained frame")]
    fn second_update_cannot_overtake_submission() {
        let mut frames = Frames::default();
        frames.begin(1);
        frames.submit(1);
        frames.begin(2);
    }

    #[test]
    #[should_panic(expected = "missing submission")]
    fn skipped_graph_cannot_be_mistaken_for_completion() {
        let mut frames = Frames::default();
        frames.begin(1);
        frames
            .finish(None, |_| panic!("must not wait for another frame"))
            .unwrap();
    }

    #[test]
    fn timeout_aborts_remaining_cases() {
        let mut frames = Frames::default();
        let mut cases = Vec::new();
        let result = ["dense", "sparse"].into_iter().try_for_each(|case| {
            cases.push(case);
            frames.begin(1);
            frames.submit(1);
            frames.finish(None, |_| false)
        });
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        assert_eq!(cases, ["dense"]);
        assert_eq!(
            (frames.submitted, frames.completed, frames.timeouts),
            (1, 0, 1)
        );
    }
}
