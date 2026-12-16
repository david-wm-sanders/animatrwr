//! Optional interactive viewer. The catalog supplies assets while ordered input
//! sets coordinate mode switches, picker interaction and playback shortcuts.
mod benchmark;
mod camera;
mod catalog;
mod controls;
mod debug;
mod i18n;
mod input;
mod photo;
mod stress_test;
mod switch;
mod ui;

pub use benchmark::{BenchmarkPreset, LabBenchPlugin, PartialGrid};
use bevy::prelude::*;
use bevy_voxel_anim::{LoopMode, VoxelAnimSet, VoxelGeometryCache, VoxelHollowing};
pub use camera::setup_scene;
pub use catalog::DemoCharacter;
pub use i18n::ViewerLanguage;
pub use stress_test::ToggleGrid;

/// Opt in at startup to the F6 shortcut, rotation button and corresponding help.
#[derive(Resource)]
pub struct ShowRotationCycle;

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

#[derive(Resource)]
struct ViewerHollowing {
    active: VoxelHollowing,
    grid_default: VoxelHollowing,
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
pub struct ViewerPlugin {
    /// Initial filter on each LAB BENCH entry, including automated runs.
    pub hollowing: VoxelHollowing,
}

impl Default for ViewerPlugin {
    fn default() -> Self {
        Self {
            hollowing: VoxelHollowing::Faces,
        }
    }
}

impl Plugin for ViewerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewerMode>()
            .insert_resource(ViewerHollowing {
                active: VoxelHollowing::Disabled,
                grid_default: self.hollowing,
            })
            .insert_resource(VoxelGeometryCache::with_shared_meshes())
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
        debug::register(app);
        i18n::register(app);
        input::register(app);
        ui::register(app);
        photo::register(app);
    }
}

#[cfg(test)]
mod tests;
