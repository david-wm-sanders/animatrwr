//! Experimental multisampled order-independent transparency for Bevy.
//!
//! Supports full-target HDR cameras with four samples and untextured,
//! unlit, constant-colour `StandardMaterial` meshes using `AlphaMode::Blend`.
//! Keep CPU mesh data available. Unsupported views retain Bevy's ordinary
//! draws. An overflowing view discards the entire participant overlay.
//!
//! Add [`MsaaOitPlugin`] once, [`MsaaOit`] to each participating 3D camera
//! and [`MsaaOitParticipant`] to selected mesh entities. The host owns camera
//! configuration. Inspect [`MsaaOitDiagnostics::camera`] after `PostUpdate`.
//!
//! ```
//! use bevy::{camera::Hdr, prelude::*};
//! use bevy_msaa_oit::{MsaaOit, MsaaOitDiagnostics, MsaaOitPlugin};
//!
//! let mut app = App::new();
//! app.add_plugins(MsaaOitPlugin);
//! let camera = app.world_mut().spawn((
//!     Camera3d::default(), Hdr, Msaa::Sample4, MsaaOit::default(),
//! )).id();
//! app.update();
//! let diagnostics = app.world().resource::<MsaaOitDiagnostics>();
//! assert_eq!(diagnostics.camera(camera), Some(Ok(())));
//! ```
#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

use bevy::{camera::Hdr, ecs::entity::EntityHashMap, prelude::*};
use thiserror::Error;

// Cross-crate trial used by the voxel dev dependency. No stable provider API.
#[doc(hidden)]
pub mod experimental;
mod geometry;
mod gpu;
mod render;

/// Install after Bevy’s default plugins. Without a renderer only validation runs.
pub struct MsaaOitPlugin;

impl Plugin for MsaaOitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MsaaOitDiagnostics>()
            .add_systems(PostUpdate, check_cameras);
        render::install(app);
    }
}

/// Requests OIT for this camera. Remove the component to opt out.
///
/// The initial path requires a [`Camera3d`] with [`Hdr`] and [`Msaa::Sample4`].
/// The plugin does not change the camera's settings.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MsaaOit {
    /// Bytes available for mesh fragment records in one reusable tile pool.
    /// This excludes list heads, output and camera attachments. The budget
    /// limits storage shared across samples, not the number of layers per pixel.
    pub fragment_pool_bytes: u32,
}

impl Default for MsaaOit {
    fn default() -> Self {
        Self {
            fragment_pool_bytes: 256 * 1024,
        }
    }
}

impl MsaaOit {
    /// One 32-byte primary record for each of four samples in a 16 × 16 tile.
    pub const MIN_FRAGMENT_POOL_BYTES: u32 = 16 * 16 * 4 * 32;

    fn check(self, camera_3d: bool, hdr: bool, msaa: Option<&Msaa>) -> Result<(), MsaaOitError> {
        if !camera_3d {
            return Err(MsaaOitError::MissingCamera3d);
        }
        if !hdr {
            return Err(MsaaOitError::MissingHdr);
        }
        let samples = msaa.ok_or(MsaaOitError::MissingMsaa)?.samples();
        if samples != 4 {
            return Err(MsaaOitError::UnsupportedSamples { samples });
        }
        if self.fragment_pool_bytes < Self::MIN_FRAGMENT_POOL_BYTES {
            return Err(MsaaOitError::InsufficientPool {
                requested: self.fragment_pool_bytes,
                minimum: Self::MIN_FRAGMENT_POOL_BYTES,
            });
        }
        Ok(())
    }
}

/// Marks a mesh for consideration by opted-in cameras that can see it.
/// Other cameras retain ordinary Bevy rendering.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct MsaaOitParticipant;

/// Configuration or rendering failure for an opted-in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MsaaOitError {
    /// A visible participant has unsupported geometry or material settings.
    #[error("unsupported OIT mesh or material on {0:?}")]
    UnsupportedMesh(Entity),
    /// The selected provider has no input component on this render view.
    #[error("the requested OIT fragment provider is absent from this view")]
    MissingProvider,
    /// Bevy has not queued every participant for this camera yet.
    #[error("waiting for all transparent draws")]
    Pending,
    /// A projected vertex has non-finite coordinates.
    #[error("non-finite projected position")]
    InvalidProjection,
    /// The prepared attachments cannot be used for this pass.
    #[error("expected a full 4x RGBA16F target and sampleable Depth32Float")]
    Attachments,
    /// The request exceeds the device's storage limits.
    #[error("OIT buffer requirements exceed device limits")]
    Capacity,
    /// The shared tile pool ran out of space.
    #[error("mesh fragment pool exhausted, overlay rejected")]
    Overflow,
    /// The device failed to report the overflow flag.
    #[error("could not read OIT completion status")]
    Readback,
    /// Settings were attached to an entity without a 3D camera.
    #[error("MSAA OIT requires Camera3d")]
    MissingCamera3d,
    /// The camera did not request an HDR colour target.
    #[error("MSAA OIT requires Hdr on the camera")]
    MissingHdr,
    /// No sample count was supplied by the camera or its plugins.
    #[error("MSAA OIT requires Msaa on the camera")]
    MissingMsaa,
    /// Only four samples per pixel are currently supported.
    #[error("MSAA OIT requires 4 samples per pixel, got {samples}")]
    UnsupportedSamples {
        /// Sample count on the camera.
        samples: u32,
    },
    /// The fragment pool cannot hold all primary records.
    #[error("fragment pool of {requested} bytes requires at least {minimum} bytes")]
    InsufficientPool {
        /// Requested pool size in bytes.
        requested: u32,
        /// Size in bytes needed before any shared spill records.
        minimum: u32,
    },
}

/// Camera configuration results from the last `PostUpdate`.
#[derive(Resource, Default)]
pub struct MsaaOitDiagnostics {
    cameras: EntityHashMap<Result<(), MsaaOitError>>,
    reports: EntityHashMap<render::Mailbox>,
}

impl MsaaOitDiagnostics {
    /// Latest completed render attempt, which can lag the camera by several frames.
    /// Returns `None` until a view has participated. Check [`Self::camera`] first.
    /// Without participating meshes the latest result is unchanged. A
    /// preparation error leaves meshes with Bevy and may draw the standalone
    /// producer over them in degraded order. Overflow rejects the overlay.
    pub fn rendered(&self, entity: Entity) -> Option<Result<(), MsaaOitError>> {
        self.reports.get(&entity)?.latest()
    }

    /// Returns `None` for an unrequested camera. A successful check covers
    /// main-world settings only. Device limits and prepared attachments must
    /// be checked separately before any draw is redirected.
    pub fn camera(&self, entity: Entity) -> Option<Result<(), MsaaOitError>> {
        self.cameras.get(&entity).copied()
    }
}

type CameraRequest<'a> = (
    Entity,
    &'a MsaaOit,
    Has<Camera3d>,
    Has<Hdr>,
    Option<&'a Msaa>,
);

fn check_cameras(cameras: Query<CameraRequest>, diagnostics: ResMut<MsaaOitDiagnostics>) {
    let diagnostics = diagnostics.into_inner();
    diagnostics.cameras.clear();
    for (entity, settings, camera_3d, hdr, msaa) in &cameras {
        let result = settings.check(camera_3d, hdr, msaa);
        if result.is_ok() {
            diagnostics.reports.entry(entity).or_default();
        }
        diagnostics.cameras.insert(entity, result);
    }
    diagnostics
        .reports
        .retain(|id, _| diagnostics.cameras.get(id) == Some(&Ok(())));
}
