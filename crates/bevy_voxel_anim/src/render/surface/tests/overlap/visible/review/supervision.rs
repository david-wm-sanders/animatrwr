//! Opt-in file protocol with tools/gpu-benchmark/supervise.py. Admission is
//! outside timings. Report progress at most four times per second plus case
//! boundaries. The supervisor owns the job even when this thread blocks.
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

#[derive(Resource)]
pub(super) struct Guard {
    events: File,
    directory: PathBuf,
    request: u32,
    last: Option<(Instant, u32)>,
}

impl Guard {
    fn check_stop(&self) {
        assert!(
            !self.directory.join("STOP").try_exists().unwrap(),
            "supervisor requested shutdown"
        );
    }

    fn wait_for(&self, acknowledgement: &str) {
        let grant = self.directory.join(acknowledgement);
        let start = Instant::now();
        loop {
            self.check_stop();
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "supervisor did not acknowledge {acknowledgement}"
            );
            if grant.try_exists().unwrap() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub(super) fn progress(&mut self, frame: u32, force: bool) {
        if let Some((time, last)) = self.last
            && (last == frame || (!force && time.elapsed() < Duration::from_millis(250)))
        {
            return;
        }
        self.check_stop();
        writeln!(self.events, "frame\t{}\t{frame}", self.request).unwrap();
        self.last = Some((Instant::now(), frame));
    }
}

pub(super) fn admit(app: &mut App, label: &str) {
    request_admission(app, label, "request");
}

pub(super) fn admit_timing(app: &mut App, label: &str) {
    request_admission(app, label, "timing");
}

// Hold the live fixture until the supervisor has sampled this exact frame.
// Both callers are outside the measured loop, after a GPU completion wait.
pub(super) fn boundary(app: &mut App, phase: &str) {
    let frame = driver::completed(app);
    let mut guard = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Guard>();
    guard.progress(frame, true);
    let request = guard.request;
    writeln!(guard.events, "boundary\t{request}\t{phase}\t{frame}").unwrap();
    guard.wait_for(&format!("sampled-{request}-{phase}"));
}

fn request_admission(app: &mut App, label: &str, kind: &str) {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let Some(path) = std::env::var_os("RWR_GPU_GUARD") else {
        return;
    };
    let directory = PathBuf::from(path);
    let request = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut guard = Guard {
        events: OpenOptions::new()
            .append(true)
            .open(directory.join("events.tsv"))
            .unwrap(),
        directory,
        request,
        last: None,
    };
    let render = app.sub_app_mut(RenderApp);
    let adapter = render.world().resource::<RenderAdapterInfo>();
    let bus = &adapter.device_pci_bus_id;
    let name = &adapter.name;
    writeln!(
        guard.events,
        "{kind}\t{request}\t{:?}\t{}\t{}\t{bus}\t{name}\t{label}",
        adapter.backend, adapter.vendor, adapter.device
    )
    .unwrap();
    guard.wait_for(&format!("go-{request}"));
    render.insert_resource(guard);
}
