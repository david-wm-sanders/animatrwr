//! One process per supervised workload. The launcher checks the resource
//! estimate before launch and at admission. The child waits for matching
//! acknowledgements, then reports completed frames at most once per 250 ms.
use bevy::{
    prelude::*,
    render::{Extract, ExtractSchedule, RenderApp, RenderStartup, renderer::RenderAdapterInfo},
};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

/// A single timed run can mark its measurement window through this resource.
/// Changes are acknowledged after completion of the corresponding render frame.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Warmup,
    Measuring,
    Finished,
}

/// Only present for the supervised two-frame trial. Leave false on the
/// final update of each batch to finish both frames before changing state.
#[derive(Resource, Default, Clone, Copy)]
pub struct QueueWindow {
    pub allow_overlap: bool,
}

/// For runner-driven apps. A normal launch keeps the existing pacing.
pub fn install_if_supervised(app: &mut App) -> bool {
    if std::env::var_os("RWR_GPU_GUARD").is_none() {
        return false;
    }
    crate::install(app, false);
    app.init_resource::<Phase>();
    if std::env::var("RWR_GPU_QUEUE_DEPTH").as_deref() == Ok("2") {
        app.init_resource::<QueueWindow>();
        app.sub_app_mut(RenderApp)
            .init_resource::<QueueWindow>()
            .add_systems(
                ExtractSchedule,
                |mut dst: ResMut<QueueWindow>, src: Extract<Res<QueueWindow>>| {
                    *dst = **src;
                },
            );
    }
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, admit_runner)
        .add_systems(
            ExtractSchedule,
            |mut commands: Commands, phase: Extract<Res<Phase>>| {
                commands.insert_resource(**phase);
            },
        );
    true
}

fn admit_runner(world: &mut World) -> Result {
    let label = std::env::var("RWR_GPU_CASE")?;
    let kind = if world.contains_resource::<QueueWindow>() {
        "timing2"
    } else {
        "timing"
    };
    request_admission(world, &label, kind)?;
    Ok(())
}

#[derive(Resource)]
pub struct Guard {
    events: File,
    directory: PathBuf,
    request: u32,
    last: Option<(Instant, u32)>,
    phase: Phase,
}

impl Guard {
    pub(super) fn queue_summary(&mut self, frames: &crate::Frames) -> io::Result<()> {
        assert_eq!(frames.submitted, frames.completed);
        writeln!(
            self.events,
            "queue\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.request,
            frames.submitted,
            frames.completed,
            frames.peak_depth,
            frames.oldest_waits,
            frames.drains,
            frames.oldest_time.as_micros(),
            frames.drain_time.as_micros()
        )
    }

    fn check_stop(&self) -> io::Result<()> {
        if self.directory.join("STOP").try_exists()? {
            return Err(io::Error::other("supervisor requested shutdown"));
        }
        Ok(())
    }

    fn wait_for(&self, acknowledgement: &str, limit: Duration) -> io::Result<()> {
        let grant = self.directory.join(acknowledgement);
        let start = Instant::now();
        loop {
            self.check_stop()?;
            if start.elapsed() >= limit {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("supervisor did not acknowledge {acknowledgement}"),
                ));
            }
            if grant.try_exists()? {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn progress(&mut self, frame: u32, force: bool) -> io::Result<()> {
        if let Some((time, last)) = self.last
            && (last == frame || (!force && time.elapsed() < Duration::from_millis(250)))
        {
            return Ok(());
        }
        self.check_stop()?;
        writeln!(self.events, "frame\t{}\t{frame}", self.request)?;
        self.last = Some((Instant::now(), frame));
        Ok(())
    }

    pub(crate) fn observe(&mut self, frame: u32, phase: Option<Phase>) -> io::Result<()> {
        let Some(phase) = phase else {
            return self.progress(frame, false);
        };
        match (self.phase, phase) {
            (Phase::Warmup, Phase::Measuring) => self.boundary(frame, "before")?,
            (Phase::Measuring, Phase::Finished) => self.boundary(frame, "after")?,
            (Phase::Finished, _) => return Err(io::Error::other("frame after final drain")),
            (prev, next) if prev == next => return self.progress(frame, false),
            _ => return Err(io::Error::other("invalid timing phase transition")),
        }
        self.phase = phase;
        Ok(())
    }

    fn boundary(&mut self, frame: u32, phase: &str) -> io::Result<()> {
        self.progress(frame, true)?;
        let request = self.request;
        writeln!(self.events, "boundary\t{request}\t{phase}\t{frame}")?;
        self.wait_for(&format!("sampled-{request}-{phase}"), crate::WAIT)
    }
}

/// Manual fixtures request admission before allocating or replacing targets.
pub fn admit(app: &mut App, label: &str) -> io::Result<()> {
    request_admission(app.sub_app_mut(RenderApp).world_mut(), label, "request")
}

pub fn admit_timing(app: &mut App, label: &str) -> io::Result<()> {
    request_admission(app.sub_app_mut(RenderApp).world_mut(), label, "timing")
}

pub fn boundary(app: &mut App, phase: &str) -> io::Result<()> {
    let frame = crate::completed(app);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Guard>()
        .boundary(frame, phase)
}

fn request_admission(world: &mut World, label: &str, kind: &str) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let Some(path) = std::env::var_os("RWR_GPU_GUARD") else {
        return Ok(());
    };
    if label.is_empty() || label.contains(['\t', '\r', '\n']) {
        return Err(io::Error::other("invalid benchmark label"));
    }
    let directory = PathBuf::from(path);
    let request = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut guard = Guard {
        events: OpenOptions::new()
            .append(true)
            .open(directory.join("events.tsv"))?,
        directory,
        request,
        last: None,
        phase: Phase::Warmup,
    };
    let adapter = world.resource::<RenderAdapterInfo>();
    let bus = &adapter.device_pci_bus_id;
    let name = &adapter.name;
    writeln!(
        guard.events,
        "{kind}\t{request}\t{:?}\t{}\t{}\t{bus}\t{name}\t{label}",
        adapter.backend, adapter.vendor, adapter.device
    )?;
    guard.wait_for(&format!("go-{request}"), crate::WAIT)?;
    world.insert_resource(guard);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Guard) {
        let dir = tempfile::tempdir().unwrap();
        let guard = Guard {
            events: File::create(dir.path().join("events.tsv")).unwrap(),
            directory: dir.path().to_owned(),
            request: 1,
            last: None,
            phase: Phase::Warmup,
        };
        (dir, guard)
    }

    #[test]
    fn missing_acknowledgement_and_stop_prevent_advancement() {
        let (dir, mut guard) = fixture();
        File::create(dir.path().join("go-2")).unwrap();
        assert_eq!(
            guard
                .wait_for("go-1", Duration::from_millis(1))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        File::create(dir.path().join("STOP")).unwrap();
        assert!(guard.wait_for("go-2", crate::WAIT).is_err());
        assert!(guard.observe(3, Some(Phase::Measuring)).is_err());
        assert_eq!(guard.phase, Phase::Warmup);
        assert!(guard.last.is_none());
    }

    #[test]
    fn final_drain_requires_a_measurement_window_and_matching_acknowledgements() {
        let (dir, mut guard) = fixture();
        for phase in ["before", "after"] {
            File::create(dir.path().join(format!("sampled-1-{phase}"))).unwrap();
        }
        assert!(guard.observe(1, Some(Phase::Finished)).is_err());
        guard.observe(3, Some(Phase::Measuring)).unwrap();
        guard.observe(5, Some(Phase::Finished)).unwrap();
        assert!(guard.observe(6, Some(Phase::Finished)).is_err());
        let records = std::fs::read_to_string(dir.path().join("events.tsv")).unwrap();
        assert_eq!(
            records,
            "frame\t1\t3\nboundary\t1\tbefore\t3\nframe\t1\t5\nboundary\t1\tafter\t5\n"
        );
    }
}
