use super::{PhotoRequest, PhotographrwrPlugin};
use bevy::prelude::*;
use rwr_catalog::{discovery::DiscoveryOptions, integration::PackageRequest};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(30);
const DISCOVERY: &str = "discovering RWR assets";
const STARTUP: &str = "initialising Bevy and the GPU adapter/device";

/// Run the standalone CLI. A blocked driver or filesystem can prevent Bevy
/// from ticking, so this entry point may terminate the process on timeout.
/// Embedded applications should install [`PhotographrwrPlugin`] directly.
pub fn run_headless(root: Option<&Path>, request: PhotoRequest) -> AppExit {
    run_headless_package(
        PackageRequest {
            discovery: DiscoveryOptions {
                rwr_dir: root.map(Path::to_owned),
                ..default()
            },
            ..default()
        },
        request,
    )
}

/// Run a package-scoped capture with the same discovery and GPU timeout as [`run_headless`].
pub fn run_headless_package(package: PackageRequest, request: PhotoRequest) -> AppExit {
    run_headless_package_with_rotation(package, request, default())
}

/// Run a package-scoped capture with an explicit bone rotation policy.
pub fn run_headless_package_with_rotation(
    package: PackageRequest,
    request: PhotoRequest,
    rotation: bevy_voxel_anim::RotationSettings,
) -> AppExit {
    let (sender, receiver) = mpsc::channel();
    let mut preparation = Preparation {
        stage: DISCOVERY,
        progress: Some(sender),
        ..default()
    };
    let mut deadline = preparation.deadline;
    std::thread::spawn(move || {
        let mut stage = DISCOVERY;
        loop {
            // Allow one second for a responsive schedule to deliver AppExit.
            let remaining =
                (deadline + Duration::from_secs(1)).saturating_duration_since(Instant::now());
            match receiver.recv_timeout(remaining) {
                Ok(next) => (stage, deadline) = next,
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    eprintln!("Photographrwr: {}", timeout_message(stage));
                    std::process::exit(1);
                }
            }
        }
    });

    let mut app = App::new();
    if let Err(error) = package.configure(&mut app) {
        eprintln!("Photographrwr: {error}");
        return AppExit::error();
    }
    preparation.advance(STARTUP);
    if preparation.stopped() {
        eprintln!("Photographrwr: {}", timeout_message(DISCOVERY));
        return AppExit::error();
    }
    app.insert_resource(preparation)
        .insert_resource(request)
        .insert_resource(rotation);
    // Bevy 0.20 expects an adapter and unwraps request_device while building
    // RenderPlugin. Keep this boundary outside the application schedule.
    if let Err(error) = initialise(|| {
        app.add_plugins(PhotographrwrPlugin);
    }) {
        eprintln!("Photographrwr: {error}");
        return AppExit::error();
    }
    if app.get_sub_app(bevy::render::RenderApp).is_none() {
        eprintln!(
            "Photographrwr: no GPU renderer available. Check your graphics driver and WGPU_BACKEND setting."
        );
        return AppExit::error();
    }
    app.run()
}

fn initialise(build: impl FnOnce()) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(build)).map_err(|payload| {
        let reason = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("unknown startup error");
        format!("Failed while {STARTUP}: {reason}")
    })
}

fn timeout_message(stage: &str) -> String {
    format!(
        "Preparation timed out after {} seconds while {stage}",
        LIMIT.as_secs()
    )
}

#[derive(Resource)]
pub(in crate::plugins) struct Preparation {
    deadline: Instant,
    stage: &'static str,
    progress: Option<Sender<(&'static str, Instant)>>,
    failure: Option<String>,
}

impl Default for Preparation {
    fn default() -> Self {
        Self {
            deadline: Instant::now() + LIMIT,
            stage: STARTUP,
            progress: None,
            failure: None,
        }
    }
}

impl Preparation {
    #[cfg(test)]
    pub(in crate::plugins) fn expire(&mut self) {
        self.deadline = Instant::now();
    }

    fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    pub(in crate::plugins) fn advance(&mut self, stage: &'static str) {
        if self.expired() {
            self.fail(timeout_message(self.stage));
            return;
        }
        self.stage = stage;
        if let Some(progress) = &self.progress {
            let _ = progress.send((stage, self.deadline));
        }
    }

    pub(super) fn take_failure(&mut self) -> Option<String> {
        self.failure.take()
    }

    pub(super) fn renew(&mut self, stage: &'static str) {
        if !self.stopped() {
            self.deadline = Instant::now() + LIMIT;
            self.advance(stage);
        }
    }

    pub(super) fn fail(&mut self, error: String) {
        self.failure.get_or_insert(error);
    }

    pub(in crate::plugins) fn finish(&mut self) -> Result<(), String> {
        self.progress.take();
        if let Some(error) = self.failure.take() {
            return Err(error);
        }
        if self.expired() {
            return Err(timeout_message(self.stage));
        }
        Ok(())
    }

    pub(in crate::plugins) fn stopped(&self) -> bool {
        self.failure.is_some() || self.expired()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_errors_preserve_adapter_and_device_details() {
        for reason in ["Unable to find a GPU!", "RequestDeviceError: device lost"] {
            let error = initialise(|| panic!("{reason}")).unwrap_err();
            assert!(error.contains(STARTUP) && error.contains(reason));
        }
    }

    #[test]
    fn deadline_is_shared_and_identifies_the_stalled_stage() {
        let mut preparation = Preparation::default();
        let deadline = preparation.deadline;
        preparation.advance("loading XML");
        assert_eq!(preparation.deadline, deadline);
        preparation.deadline = Instant::now();
        preparation.advance("spawning");
        assert!(preparation.stopped());
        assert_eq!(
            preparation.finish().unwrap_err(),
            timeout_message("loading XML")
        );
    }

    #[test]
    fn first_failure_wins_and_finishing_disarms_the_watchdog() {
        let (sender, receiver) = mpsc::channel();
        let mut preparation = Preparation {
            progress: Some(sender),
            ..default()
        };
        preparation.advance("spawning");
        assert_eq!(receiver.try_recv(), Ok(("spawning", preparation.deadline)));
        preparation.fail("missing model".into());
        preparation.fail("later error".into());
        assert_eq!(preparation.finish().unwrap_err(), "missing model");
        assert_eq!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
