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
        "request\t{request}\t{:?}\t{}\t{}\t{bus}\t{name}\t{label}",
        adapter.backend, adapter.vendor, adapter.device
    )
    .unwrap();
    let grant = guard.directory.join(format!("go-{request}"));
    let start = Instant::now();
    loop {
        guard.check_stop();
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "supervisor did not admit {label}"
        );
        if grant.try_exists().unwrap() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    render.insert_resource(guard);
}
