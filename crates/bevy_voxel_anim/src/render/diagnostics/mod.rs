//! Conservative visibility, point compaction and asynchronous live counts.
//! The optional offline probe reuses these kernels on private targets.
use bevy::prelude::Resource;

/// Optional root labels for Ultra fade diagnostics. Keep them off the actors
/// so tracing preserves their archetypes even when two roots share an asset.
#[cfg(feature = "ultra-fade-trace-cpu")]
#[derive(Resource, Default)]
pub struct UltraFadeTraceLabels(pub bevy::ecs::entity::EntityHashMap<String>);

pub(in crate::render) mod compaction;
pub(in crate::render) mod live;
#[cfg(feature = "visibility-probe")]
pub use super::raster::{adaptive_tiles_fit, enable_adaptive_tile_trial};
pub use live::{VisibilityDiagnostics, VisibilityMode, VisibilityReading};
pub(in crate::render) mod visibility;

/// Legacy marker for strict compute-indirect compaction. New hosts should use
/// [`crate::VoxelRenderPreferences::compacted_with_fallback`] instead.
#[derive(Resource)]
pub struct CompactBenchmark;

pub(super) const MAX_DRAWS: u32 = 512;

#[cfg(feature = "visibility-probe")]
mod probe;
#[cfg(feature = "visibility-probe")]
pub(super) use probe::register;
#[cfg(feature = "visibility-probe")]
pub use probe::{CharacterDraw, Frame, HardwareDraw, HardwareFrame, RedrawStats, VisibilityProbe};
#[cfg(feature = "visibility-probe")]
pub use visibility::VisibilitySweep;

/// Render-world camera marker for the Plan 33 main-only reference.
/// Only affects direct opaque draws. Indirect, surface and probe passes
/// have independent instance ranges and must stay off for this comparison.
#[cfg(feature = "visibility-probe")]
#[derive(bevy::prelude::Component)]
pub struct MainOnlyBillboards;
