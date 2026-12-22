//! Trial shader specialisation for Plan 37. The source boundary is provisional.
//! The mesh renderer always selects [`ResolveShader::MeshOnly`]. The mixed
//! variant binds a second input only on explicitly selected render views.

pub use crate::render::retained_outputs;
use crate::{MsaaOitError, render::Report};
use bevy::{
    prelude::{Component, Entity, URect, World},
    render::{
        render_resource::{
            BindGroup, BindGroupLayout, Buffer, BufferInitDescriptor, BufferUsages, CommandEncoder,
            WgpuLimits,
        },
        renderer::RenderDevice,
    },
};
use std::{any::TypeId, borrow::Cow};

/// One complete WGSL module with the same entry points in either variant.
#[derive(Clone, Copy)]
pub enum ResolveShader<'a> {
    /// Uses only the compositor's group 0 resources.
    MeshOnly,
    /// Supplies the sample traversal functions in place of `mesh_only.wgsl`.
    /// The additional input owns group 1. Both paths share capture, sorting,
    /// deep replay and the final premultiplied blend.
    Mixed(&'a str),
}

impl ResolveShader<'_> {
    /// Check group 0 and the input's optional group 1 before GPU creation.
    pub(crate) fn check_limits(
        limits: &WgpuLimits,
        extra: Option<Bindings>,
    ) -> Result<(), MsaaOitError> {
        let (groups, last_binding, storage) = match extra {
            None => (1, 5, 3),
            Some(input) => (
                2,
                5.max(input.last),
                3_u32
                    .checked_add(input.storage)
                    .ok_or(MsaaOitError::Capacity)?,
            ),
        };
        if limits.max_bind_groups < groups
            || limits.max_bindings_per_bind_group <= last_binding
            || limits.max_storage_buffers_per_shader_stage < storage
            || limits.max_sampled_textures_per_shader_stage < 1
            || limits.max_compute_workgroup_size_x < 8
            || limits.max_compute_workgroup_size_y < 8
            || limits.max_compute_workgroup_size_z < 1
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_compute_workgroups_per_dimension < 4
        {
            return Err(MsaaOitError::Capacity);
        }
        Ok(())
    }

    /// Assemble the same source used for pipeline creation and validation.
    pub fn source(self) -> Cow<'static, str> {
        match self {
            Self::MeshOnly => Cow::Borrowed(concat!(
                include_str!("mesh.wgsl"),
                "\n",
                include_str!("mesh_only.wgsl")
            )),
            Self::Mixed(input) => Cow::Owned(format!("{}\n{input}", include_str!("mesh.wgsl"))),
        }
    }
}

/// Record the producer's GPU work once per active view, then return group 1
/// for that same frame. The supplied layout comes from the mixed pipeline.
/// This trial hook runs in the render world on the compositor's encoder.
pub type Gather = fn(&World, Entity, &mut CommandEncoder, &BindGroupLayout) -> BindGroup;

/// Record the producer's own gather, ordering and blend when no mesh
/// participates. This callback never runs alongside the mixed resolve.
pub type Standalone = fn(&World, Entity, &mut CommandEncoder);

/// Extra compute resources beyond the compositor's three storage buffers.
/// Binding gaps count towards the last index, but consume no storage slots.
#[derive(Clone, Copy)]
pub struct Bindings {
    /// Highest group 1 binding number, inclusive.
    pub last: u32,
    /// Number of group 1 storage buffers.
    pub storage: u32,
}

/// Workspace trial. One render-world component type identifies one immutable
/// shader and binding layout. Use a distinct type for a different layout.
/// Camera data and scratch belong to the component, never the pipeline cache.
pub trait FragmentProvider: Component {
    /// Device requirements for the provider's group 1.
    const BINDINGS: Bindings;
    /// Record the input work and bind its current buffers on the same encoder.
    const GATHER: Gather;
    /// Draw alone with no participating mesh, or over Bevy's ordinary meshes
    /// on a reported preparation failure. Overflow rejects the whole overlay.
    const STANDALONE: Standalone;

    /// Supply `Cursor`, `begin_sample`, `next_key` and `colour`. Traversal must be
    /// repeatable from a copied cursor for exact replay of deep samples.
    fn shader() -> String;
}

// Erase the type once at registration. No per-fragment Rust dispatch or
// device handles here. Cached pipelines live in the device's Routes resource.
pub(crate) struct Registration {
    pub key: TypeId,
    pub shader: fn() -> String,
    pub gather: Gather,
    pub standalone: Standalone,
}

/// Select one extra provider on a render-world view. Without this component
/// the compositor uses only its own mesh list, without an extra bind group.
#[derive(Component)]
pub struct ProviderView {
    pub(crate) input: &'static Registration,
    pub(crate) bounds: Option<URect>,
}

impl ProviderView {
    /// Attach alongside the matching input component. Missing inputs reject
    /// the request before ownership of Bevy's mesh draws changes.
    pub fn new<P: FragmentProvider>(device: &RenderDevice) -> Result<Self, MsaaOitError> {
        ResolveShader::check_limits(&device.limits(), Some(P::BINDINGS))?;
        Ok(Self {
            input: const {
                &Registration {
                    key: TypeId::of::<P>(),
                    shader: P::shader,
                    gather: P::GATHER,
                    standalone: P::STANDALONE,
                }
            },
            bounds: None,
        })
    }

    /// Restrict additional tiles to a conservative, half-open screen rectangle.
    /// Mesh tiles are always included. Refresh the bounds whenever the camera,
    /// target or contributors change. Omit them for moving fixtures.
    #[must_use]
    pub const fn with_bounds(mut self, bounds: URect) -> Self {
        self.bounds = Some(bounds);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_binding_indices_and_storage_counts_before_compilation() {
        // Include a layout with sparse bindings unlike the voxel producer.
        for (input, groups, bindings, buffers) in [
            (None, 1, 6, 3),
            (
                Some(Bindings {
                    last: 10,
                    storage: 1,
                }),
                2,
                11,
                4,
            ),
            (
                Some(Bindings {
                    last: 13,
                    storage: 5,
                }),
                2,
                14,
                8,
            ),
        ] {
            let limits = WgpuLimits {
                max_bind_groups: groups,
                max_bindings_per_bind_group: bindings,
                max_storage_buffers_per_shader_stage: buffers,
                ..Default::default()
            };
            assert_eq!(ResolveShader::check_limits(&limits, input), Ok(()));
            for short in [
                WgpuLimits {
                    max_bind_groups: groups - 1,
                    ..limits.clone()
                },
                WgpuLimits {
                    max_bindings_per_bind_group: bindings - 1,
                    ..limits.clone()
                },
                WgpuLimits {
                    max_storage_buffers_per_shader_stage: buffers - 1,
                    ..limits.clone()
                },
                WgpuLimits {
                    max_compute_invocations_per_workgroup: 63,
                    ..limits
                },
            ] {
                assert_eq!(
                    ResolveShader::check_limits(&short, input),
                    Err(MsaaOitError::Capacity)
                );
            }
        }
    }
}

/// Optional render-world CPU samples for the supervised single-view trial.
/// Drain between windows. Leave absent in ordinary rendering and serial runs.
#[derive(bevy::prelude::Resource, Default)]
pub struct CpuProfile(std::sync::Mutex<Vec<(&'static str, f64)>>);

impl CpuProfile {
    /// Record a completed host interval in milliseconds.
    pub fn record(&self, name: &'static str, start: std::time::Instant) {
        let ms = start.elapsed().as_secs_f64() * 1000.;
        if let Ok(mut rows) = self.0.lock() {
            rows.push((name, ms));
        }
    }

    /// Take the measurements accumulated since the last call.
    pub fn take(&self) -> Vec<(&'static str, f64)> {
        self.0
            .lock()
            .map_or_else(|_| Vec::new(), |mut rows| std::mem::take(&mut *rows))
    }
}

/// Opt a render-world view into bounded tile batching for the 5I comparison.
#[derive(Component, Default)]
pub struct TileBatching {
    tiles: std::sync::atomic::AtomicUsize,
    batches: std::sync::atomic::AtomicUsize,
    pub(crate) merge_runs: bool,
    pub(crate) instance_triangles: bool,
    runs: std::sync::atomic::AtomicUsize,
    scissors: std::sync::atomic::AtomicUsize,
    draws: std::sync::atomic::AtomicUsize,
}

impl TileBatching {
    /// Share a capture scissor across touching tiles with identical draw lists.
    pub fn horizontal_runs() -> Self {
        Self {
            merge_runs: true,
            ..Self::default()
        }
    }

    /// Combine horizontal runs and draw each consecutive range of triangle IDs
    /// as instances. Gaps and out-of-order keys always start a new draw.
    pub fn instanced_runs() -> Self {
        Self {
            instance_triangles: true,
            ..Self::horizontal_runs()
        }
    }

    pub(crate) fn record_capture(&self, runs: usize, scissors: usize, draws: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.runs.store(runs, Relaxed);
        self.scissors.store(scissors, Relaxed);
        self.draws.store(draws, Relaxed);
    }

    /// Nonempty runs, scissor changes and draws in the last encoded capture.
    /// Read after the synchronous render update has finished.
    pub fn capture_counts(&self) -> (usize, usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (
            self.runs.load(Relaxed),
            self.scissors.load(Relaxed),
            self.draws.load(Relaxed),
        )
    }

    pub(crate) fn record(&self, tiles: usize, batches: usize) {
        use std::sync::atomic::Ordering::Relaxed;
        self.tiles.store(tiles, Relaxed);
        self.batches.store(batches, Relaxed);
    }

    /// Tile and batch counts from the last preparation. Read after the
    /// synchronous render update has finished.
    pub fn counts(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.tiles.load(Relaxed), self.batches.load(Relaxed))
    }
}

/// Single-view diagnostic experiment. While installed, GPU rejection is immediate
/// but CPU reports are deferred until the caller removes and finishes the batch.
/// Install only for a bounded window on a synchronous test renderer.
#[derive(bevy::prelude::Resource)]
#[must_use]
pub struct StatusBatch {
    words: Buffer,
    reports: std::sync::Mutex<Vec<Report>>,
}

impl StatusBatch {
    const CAPACITY: usize = 128;

    /// Initialise unused slots to an invalid value so a missed copy cannot pass.
    pub fn new(device: &RenderDevice) -> Self {
        Self {
            words: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("OIT supervised status window"),
                contents: &[0xff; Self::CAPACITY * 4],
                usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            }),
            reports: std::sync::Mutex::new(Vec::with_capacity(Self::CAPACITY)),
        }
    }

    /// A full batch leaves subsequent frames on the normal reporting path.
    pub(crate) fn record(
        &self,
        encoder: &mut CommandEncoder,
        lists: &Buffer,
        report: &Report,
    ) -> bool {
        let Ok(mut reports) = self.reports.lock() else {
            return false;
        };
        if reports.len() == Self::CAPACITY {
            return false;
        }
        encoder.copy_buffer_to_buffer(lists, 0, &self.words, reports.len() as u64 * 4, 4);
        reports.push(report.clone());
        true
    }

    /// Fetch the used prefix once, then publish diagnostics in submission order.
    /// Returns each flag, including overflows followed by successful frames.
    pub fn finish(
        self,
        read: impl FnOnce(&Buffer, u64) -> Vec<u32>,
    ) -> Result<Vec<u32>, MsaaOitError> {
        let reports = self
            .reports
            .into_inner()
            .map_err(|_| MsaaOitError::Readback)?;
        if reports.is_empty() {
            return Ok(Vec::new());
        }
        let flags = read(&self.words, reports.len() as u64 * 4);
        if reports.len() != flags.len() || flags.iter().any(|&flag| flag > 1) {
            for report in reports {
                report.finish(Err(MsaaOitError::Readback));
            }
            return Err(MsaaOitError::Readback);
        }
        for (report, &flag) in reports.into_iter().zip(&flags) {
            report.finish(if flag == 0 {
                Ok(())
            } else {
                Err(MsaaOitError::Overflow)
            });
        }
        Ok(flags)
    }
}
