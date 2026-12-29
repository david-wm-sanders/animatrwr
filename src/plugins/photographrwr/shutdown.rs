use super::{PhotoRequest, PhotographrwrPlugin};
use bevy::prelude::*;
use bevy_voxel_anim::{BillboardError, BoundsError, SnapshotError, VoxelSpawnError};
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
    run_headless_package_with_renderer(package, request, rotation, default())
}

/// Run a package-scoped capture with startup rendering preferences.
pub fn run_headless_package_with_renderer(
    package: PackageRequest,
    request: PhotoRequest,
    rotation: bevy_voxel_anim::RotationSettings,
    preferences: bevy_voxel_anim::VoxelRenderPreferences,
) -> AppExit {
    run(package, request, rotation, preferences, None)
}

/// Require compute rasterisation and Standard composition for every voxel photograph.
pub fn run_headless_package_with_raster(
    package: PackageRequest,
    request: PhotoRequest,
    rotation: bevy_voxel_anim::RotationSettings,
) -> AppExit {
    use bevy_voxel_anim::{VoxelFallback, VoxelPath, VoxelRasterBudget, VoxelRenderPreferences};
    run(
        package,
        request,
        rotation,
        VoxelRenderPreferences::new(VoxelPath::ComputeDirect, VoxelFallback::RequireRequested),
        Some(VoxelRasterBudget(2 << 30)),
    )
}

fn run(
    package: PackageRequest,
    request: PhotoRequest,
    rotation: bevy_voxel_anim::RotationSettings,
    preferences: bevy_voxel_anim::VoxelRenderPreferences,
    raster: Option<bevy_voxel_anim::VoxelRasterBudget>,
) -> AppExit {
    if preferences.gpu_visibility() {
        eprintln!(
            "Photographrwr: GPU visibility is experimental. Choose a verified billboard path."
        );
        return AppExit::error();
    }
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
                    eprintln!("Photographrwr: {}", PreparationError::Timeout(stage));
                    std::process::exit(1);
                }
            }
        }
    });

    let mut app = App::new();
    if let Some(budget) = raster {
        app.insert_resource(budget);
    }
    if let Err(error) = package.configure(&mut app) {
        eprintln!("Photographrwr: {error}");
        return AppExit::error();
    }
    preparation.advance(STARTUP);
    if preparation.stopped() {
        eprintln!("Photographrwr: {}", PreparationError::Timeout(DISCOVERY));
        return AppExit::error();
    }
    app.insert_resource(preferences)
        .insert_resource(preparation)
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

/// Keep plugin failures intact until the viewer, batch or single-shot reporter handles them.
#[derive(Debug, thiserror::Error)]
pub(in crate::plugins) enum PreparationError {
    #[error("Preparation timed out after {seconds} seconds while {0}", seconds = LIMIT.as_secs())]
    Timeout(&'static str),
    #[error("{0}")]
    Spawn(#[from] VoxelSpawnError),
    #[error("{0}")]
    Snapshot(#[from] SnapshotError),
    #[error("{0}")]
    Billboard(#[from] BillboardError),
    #[error("{0}")]
    Bounds(#[from] BoundsError),
    #[error("Cannot save '{}': {source}", path.display())]
    Save {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Message(String),
}

impl From<String> for PreparationError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

impl From<&'static str> for PreparationError {
    fn from(message: &'static str) -> Self {
        Self::Message(message.into())
    }
}

#[derive(Resource)]
pub(in crate::plugins) struct Preparation {
    deadline: Instant,
    stage: &'static str,
    progress: Option<Sender<(&'static str, Instant)>>,
    failure: Option<PreparationError>,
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
            self.fail(PreparationError::Timeout(self.stage));
            return;
        }
        self.stage = stage;
        if let Some(progress) = &self.progress {
            let _ = progress.send((stage, self.deadline));
        }
    }

    /// A batch may consume a model failure and continue. An expired deadline
    /// remains terminal even after its diagnostic has been taken.
    pub(super) fn take_failure(&mut self) -> Option<PreparationError> {
        self.failure.take().or_else(|| {
            self.expired()
                .then_some(PreparationError::Timeout(self.stage))
        })
    }

    pub(super) fn renew(&mut self, stage: &'static str) {
        if !self.stopped() {
            self.deadline = Instant::now() + LIMIT;
            self.advance(stage);
        }
    }

    pub(super) fn fail(&mut self, error: impl Into<PreparationError>) {
        self.failure.get_or_insert_with(|| error.into());
    }

    pub(in crate::plugins) fn finish(&mut self) -> Result<(), PreparationError> {
        self.progress.take();
        self.take_failure().map_or(Ok(()), Err)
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
        assert!(matches!(
            preparation.finish(),
            Err(PreparationError::Timeout("loading XML"))
        ));
        assert!(preparation.stopped());
    }

    #[test]
    fn consuming_a_model_error_allows_progress_but_a_timeout_stops_the_batch() {
        let mut preparation = Preparation::default();
        preparation.fail(VoxelSpawnError::ClipNotFound("missing".into()));
        assert!(matches!(
            preparation.take_failure(),
            Some(PreparationError::Spawn(_))
        ));
        preparation.renew("second model");
        assert!(!preparation.stopped());
        preparation.expire();
        assert!(matches!(
            preparation.take_failure(),
            Some(PreparationError::Timeout("second model"))
        ));
        preparation.renew("third model");
        assert!(preparation.stopped());
        assert_eq!(preparation.stage, "second model");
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
        preparation.fail(VoxelSpawnError::ClipNotFound("missing".into()));
        preparation.fail("later error");
        preparation.expire();
        assert!(matches!(preparation.finish(),
            Err(PreparationError::Spawn(VoxelSpawnError::ClipNotFound(name))) if name == "missing"));
        assert_eq!(receiver.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
