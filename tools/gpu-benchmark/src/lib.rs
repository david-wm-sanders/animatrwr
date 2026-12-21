//! Serial GPU benchmark support. Only install in a synchronous benchmark app.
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
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(10);
pub const TAG: &str = "render/benchmark_frame";

#[derive(Resource, Debug, Default)]
struct Frames {
    attempted: u32,
    submitted: u32,
    completed: u32,
    timeouts: u32,
}

impl Frames {
    fn begin(&mut self, id: u32) {
        assert_eq!(self.attempted, self.completed, "undrained frame: {self:?}");
        assert_eq!(id, self.attempted + 1, "skipped render update: {self:?}");
        self.attempted = id;
    }

    fn submit(&mut self, id: u32) {
        assert_eq!(id, self.attempted);
        assert_eq!(id, self.submitted + 1);
        self.submitted = id;
    }

    fn finish(&mut self, wait: impl FnOnce(Duration) -> bool) -> std::io::Result<()> {
        assert_eq!(
            self.submitted, self.attempted,
            "missing submission: {self:?}"
        );
        assert_eq!(self.completed + 1, self.submitted);
        if !wait(WAIT) {
            self.timeouts += 1;
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("GPU completion failed or timed out: {self:?}"),
            ));
        }
        self.completed = self.submitted;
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
    guard: Option<ResMut<supervision::Guard>>,
    phase: Option<Res<supervision::Phase>>,
) -> Result {
    frames.finish(|timeout| {
        // Native wgpu waits for the latest submission on this app's queue.
        device
            .poll(PollType::Wait {
                submission_index: None,
                timeout: Some(timeout),
            })
            .is_ok_and(|status| status.wait_finished())
    })?;
    if let Some(mut guard) = guard {
        guard.observe(frames.completed, phase.as_deref().copied())?;
    }
    Ok(())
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
            frames
                .finish(|budget| budget >= Duration::from_millis(3))
                .unwrap();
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
                    .finish(|limit| {
                        assert!(limit >= Duration::from_millis(3));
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
            .finish(|_| panic!("must not wait for another frame"))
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
            frames.finish(|deadline| Duration::from_secs(11) <= deadline)
        });
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        assert_eq!(cases, ["dense"]);
        assert_eq!(
            (frames.submitted, frames.completed, frames.timeouts),
            (1, 0, 1)
        );
    }
}
