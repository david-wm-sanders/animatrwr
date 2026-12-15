//! Optional interactive viewer. The catalog supplies assets while ordered input
//! sets coordinate mode switches, picker interaction and playback shortcuts.
mod benchmark;
mod camera;
mod catalog;
mod controls;
mod debug;
mod photo;
mod stress_test;
mod ui;

pub use crate::catalog::{DiscoveredRwrFiles, configure_rwr_source};
pub use crate::plugins::voxel_anim::VoxelHollowing;
use crate::{
    VoxelAnimSet,
    plugins::voxel_anim::{LoopMode, VoxelGeometryCache},
};
pub use benchmark::{BenchmarkPreset, LabBenchPlugin, PartialGrid};
use bevy::prelude::*;
pub use camera::setup_scene;
pub use catalog::DemoCharacter;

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

/// Installs the interactive viewer after [`crate::VoxelAnimPlugin`].
///
/// Includes the fallback character, camera controllers, model catalog, controls,
/// picker, HUD, skeleton overlay and stress test. Call [`configure_rwr_source`]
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
        ui::register(app);
        photo::register(app);
    }
}

#[cfg(test)]
mod tests;
