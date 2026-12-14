use super::{PendingSelection, SelectionLoader};
use crate::VoxelAnimPlugin;
use bevy::{app::ScheduleRunnerPlugin, prelude::*, window::ExitCondition, winit::WinitPlugin};
use std::{path::PathBuf, time::Duration};

/// Playback sampling requested for an export.
#[derive(Debug, PartialEq)]
pub enum Sampling {
    /// Single pose at the given playback time in seconds.
    Pose(f32),
    /// Complete sequence, using authored keyframes when no rate is given.
    Sequence {
        /// Frames per second of playback.
        fps: Option<f32>,
    },
}

/// Validated export settings, independent of the command-line parser.
#[derive(Resource, Debug)]
pub struct PhotoRequest {
    /// Model stem, or None for the whole catalogue.
    pub model: Option<String>,
    /// Clip name or numeric alias.
    pub animation: String,
    /// Pose or sequence timing.
    pub sampling: Sampling,
    /// PNG file or export directory.
    pub output: PathBuf,
    /// Allow replacing existing files.
    pub overwrite: bool,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Horizontal orbit in degrees.
    pub yaw: f32,
    /// Vertical orbit in degrees.
    pub pitch: f32,
    /// Camera roll in degrees.
    pub roll: f32,
    /// Magnification relative to fitted framing.
    pub zoom: f32,
    /// Vertical field of view in degrees.
    pub fov: f32,
    /// Explicit camera distance in world units.
    pub distance: Option<f32>,
    /// Explicit world-space orbit centre.
    pub target: Option<[f32; 3]>,
    /// Automatic fit margin per side in percent.
    pub padding: f32,
}

/// Installs the complete windowless application, including Bevy's renderer.
/// Register the RWR source and insert a [PhotoRequest] before running.
pub struct PhotographrwrPlugin;

impl Plugin for PhotographrwrPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
            ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / 60.0)),
            VoxelAnimPlugin,
        ))
        .add_systems(Startup, start_loading)
        .add_systems(
            Update,
            wait_for_assets.run_if(resource_exists::<PendingSelection>),
        );
    }
}

fn start_loading(
    request: Res<PhotoRequest>,
    loader: SelectionLoader,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    match loader.request(request.model.as_deref(), &request.animation) {
        Ok(pending) => commands.insert_resource(pending),
        Err(error) => {
            eprintln!("Photographrwr: {error}");
            exit.write(AppExit::error());
        }
    }
}

fn wait_for_assets(
    pending: Res<PendingSelection>,
    loader: SelectionLoader,
    mut exit: MessageWriter<AppExit>,
) {
    match loader.ready(&pending) {
        Ok(false) => return,
        Ok(true) => eprintln!(
            "Photographrwr: XML loaded. Character preparation and PNG capture are pending."
        ),
        Err(error) => eprintln!("Photographrwr: {error}"),
    }
    // Until capture is implemented, never signal a successful export.
    exit.write(AppExit::error());
}
