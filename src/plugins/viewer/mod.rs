//! Optional interactive viewer. The catalog supplies assets while ordered input
//! sets coordinate mode switches, picker interaction and playback shortcuts.
mod benchmark;
mod camera;
mod catalog;
mod controls;
mod debug;
mod glow;
mod i18n;
mod input;
mod opacity;
mod photo;
pub mod settings;
mod stress_test;
mod switch;
mod ui;

pub use benchmark::{BenchmarkPreset, LabBenchPlugin, PartialGrid};
use bevy::prelude::*;
use bevy_msaa_oit::MsaaOitPlugin;
use bevy_voxel_anim::{LoopMode, VoxelAnimSet};
pub use camera::setup_scene;
pub use catalog::{DemoCharacter, ViewerStartup};
pub use i18n::ViewerLanguage;
pub use opacity::{OpacityAction, OpacityMode};
pub use stress_test::ToggleGrid;

/// Opt in at startup to the F6 shortcut, rotation button and corresponding help.
#[derive(Resource)]
pub struct ShowRotationCycle;

/// Session-only trial for simultaneous camera fades on High and Ultra.
#[doc(hidden)]
#[derive(Resource)]
pub struct OitFadeTrial;

/// Viewer preferences for the controls panel and skeleton overlay.
#[derive(Resource)]
pub struct AnimationViewer {
    /// Show the particle constraints over the rendered characters.
    pub show_sticks: bool,
    /// Show frame statistics, the current selection and shortcuts.
    pub show_ui: bool,
}

impl Default for AnimationViewer {
    fn default() -> Self {
        Self {
            show_sticks: false,
            show_ui: true,
        }
    }
}

#[derive(Resource, Default, Eq, PartialEq)]
enum ViewerMode {
    #[default]
    SingleModel,
    StressTest,
}

// Preserve input priority across independently registered viewer systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
enum ViewerSet {
    Mode,
    Search,
    Shortcuts,
}

/// Installs the interactive viewer after [`bevy_voxel_anim::VoxelAnimPlugin`].
///
/// Includes the fallback character, camera controllers, model catalog, controls,
/// picker, HUD, skeleton overlay and stress test. Call [`rwr_catalog::integration::configure_rwr_source`]
/// before `DefaultPlugins` to enable external game data.
#[derive(Default)]
pub struct ViewerPlugin;

impl ViewerPlugin {
    /// Install a windowless GPU viewer after configuring any external asset sources.
    /// The host supplies the runner cadence and must request exit explicitly.
    pub fn install_offscreen(app: &mut App, size: UVec2, runner: bevy::app::ScheduleRunnerPlugin) {
        use bevy::{camera::RenderTarget, render::render_resource::TextureFormat};

        super::windowless::install(app, runner);
        app.add_plugins(Self).add_systems(
            PostStartup,
            move |mut target: Single<&mut RenderTarget, With<camera::ViewerCamera>>,
                  mut images: ResMut<Assets<Image>>| {
                let image =
                    Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
                **target = RenderTarget::Image(images.add(image).into());
            },
        );
    }
}

impl Plugin for ViewerPlugin {
    fn build(&self, app: &mut App) {
        // The host may already use OIT for other cameras. Each view opts in separately.
        if !app.is_plugin_added::<MsaaOitPlugin>() {
            app.add_plugins(MsaaOitPlugin);
        }
        app.init_resource::<ViewerMode>()
            .init_resource::<AnimationViewer>()
            .init_resource::<LoopMode>()
            .init_resource::<bevy_voxel_anim::RotationSettings>()
            .configure_sets(
                Update,
                (ViewerSet::Mode, ViewerSet::Search, ViewerSet::Shortcuts)
                    .chain()
                    .in_set(VoxelAnimSet::Controls),
            )
            .add_plugins((stress_test::StressTestPlugin, camera::ViewerCameraPlugin));
        catalog::register(app);
        controls::register(app);
        settings::autosave::register(app);
        debug::register(app);
        i18n::register(app);
        input::register(app);
        ui::register(app);
        opacity::register(app);
        glow::register(app);
        photo::register(app);
    }
}

#[cfg(test)]
mod tests;
