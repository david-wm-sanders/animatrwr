use crate::{VoxelPoint8, pool::Lease};
use bevy::{
    camera::visibility::{VisibilityClass, add_visibility_class},
    prelude::*,
    render::{renderer::RenderDevice, storage::ShaderBuffer},
};
use half::f16;
use thiserror::Error;
/// One indexed draw for both the main and outline layers.
/// A separate visibility class keeps these draws out of the stock mesh queue.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(Transform, Visibility, VisibilityClass)]
#[component(on_add = add_visibility_class::<BillboardDraw>)]
pub struct BillboardDraw {
    /// Number of quads to draw from the shared index buffer.
    pub point_count: usize,
}

/// Resources owned by one live or frozen render child. [`bevy::mesh::MeshTag`] selects its pose row.
/// Extraction clones this component to pin the range until the render world releases it.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct BillboardBuffers {
    /// Exact range within the pooled point page, including its lifetime.
    pub points: Lease<VoxelPoint8>,
    /// Live pose table or independent frozen pose buffer.
    pub poses: Handle<ShaderBuffer>,
}

/// Invalid billboard dimensions before rounding to the GPU representation.
#[derive(Debug, Error, PartialEq)]
#[non_exhaustive]
pub enum BillboardError {
    /// The main or expanded outline width is non-positive or non-finite.
    #[error("Invalid billboard width")]
    InvalidWidth(f32),
    /// The outline depth offset is not finite.
    #[error("Non-finite outline depth offset")]
    InvalidDepthOffset(f32),
}

/// Optional global styling applied to live draws without mutating their uniforms.
/// Frozen snapshots retain the effective Classic styling from capture time.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct VoxelOutlineSettings {
    /// Hide ink without changing the active renderer.
    pub enabled: bool,
    /// Linear RGB for default black ink. Preserve local tints and alpha effects.
    pub colour: Vec3,
    /// Scale Classic's extra width and Standard's projected width before clamping.
    pub thickness: f32,
    /// Minimum Standard exterior radius in pixels (1 to 2).
    pub minimum_width: f32,
    /// Maximum Standard exterior radius in pixels (2 to 4).
    pub maximum_width: f32,
}

impl Default for VoxelOutlineSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            colour: Vec3::ZERO,
            thickness: 1.,
            minimum_width: 1.,
            maximum_width: 4.,
        }
    }
}

impl VoxelOutlineSettings {
    pub fn apply(self, mut local: SkinnedUniforms) -> SkinnedUniforms {
        if self.enabled {
            if local.outline_color.truncate() == Vec3::ZERO {
                local.outline_color = self.colour.extend(local.outline_color.w);
            }
            local.outline_offset *= self.thickness;
        } else {
            local.outline_color = Vec4::ZERO;
            local.outline_offset = 0.;
        }
        local
    }

    pub fn width(self, projected: f32) -> f32 {
        let min = self.minimum_width.clamp(1., 2.);
        let max = self.maximum_width.clamp(2., 4.);
        (0.25 * projected * self.thickness).max(min).min(max)
    }
}

/// Appearance of both layers in a single draw. Frozen photographs retain a copy.
/// The renderer rounds the final width (in tenths of a world unit) and depth
/// bias (in world units) to binary16. Width saturates to the positive normal
/// range and bias to `0..=65_504`. A non-positive width or non-finite dimension
/// invalidates the draw.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SkinnedUniforms {
    /// Linear RGBA used for the silhouette. Extraction clamps each channel to
    /// the 0..=1 range and rounds it to the nearest 8-bit value.
    pub outline_color: Vec4,
    /// Billboard width and height in world units.
    pub point_size: f32,
    /// Extra width per side. The outline width is `point_size + 2 * outline_offset`.
    pub outline_offset: f32,
    /// Effective bone palette flag after appearance updates.
    /// Use the adapter to control this on a live child.
    pub bone_color_mode: u32,
    /// Distance away from the camera in world units, applied only to outline depth.
    pub outline_depth_offset: f32,
}

// Use the same rounded dimensions for extraction, culling and camera fitting.
pub struct BillboardDimensions {
    main_tenths: f16,
    outline_tenths: f16,
    pub bias: f16,
}

impl BillboardDimensions {
    // Match the shader. Both default widths (15 and 19 tenths) pack exactly.
    pub fn max_width(&self) -> f32 {
        self.main_tenths.to_f32().max(self.outline_tenths.to_f32()) * 0.1
    }

    pub fn packed_widths(&self) -> u32 {
        u32::from(self.main_tenths.to_bits()) | (u32::from(self.outline_tenths.to_bits()) << 16)
    }
}

impl SkinnedUniforms {
    pub fn dimensions(&self) -> Result<BillboardDimensions, BillboardError> {
        fn tenths(width: f32) -> Result<f16, BillboardError> {
            if !width.is_finite() || width <= 0. {
                return Err(BillboardError::InvalidWidth(width));
            }
            Ok(f16::from_f32(
                (width * 10.).clamp(f16::MIN_POSITIVE.to_f32(), f16::MAX.to_f32()),
            ))
        }
        let bias = self.outline_depth_offset;
        if !bias.is_finite() {
            return Err(BillboardError::InvalidDepthOffset(bias));
        }
        Ok(BillboardDimensions {
            main_tenths: tenths(self.point_size)?,
            outline_tenths: tenths(self.point_size + 2. * self.outline_offset)?,
            // Canonicalise negative zero too. Only the 15 magnitude bits are stored.
            bias: if bias > 0. {
                f16::from_f32(bias.min(f16::MAX.to_f32()))
            } else {
                f16::ZERO
            },
        })
    }
}

impl Default for SkinnedUniforms {
    fn default() -> Self {
        Self {
            outline_color: Vec4::new(0., 0., 0., 1.0),
            point_size: 1.5,
            outline_offset: 0.2,
            bone_color_mode: 0,
            // Clear adjacent voxel steps on slopes while retaining deeper limb contours.
            outline_depth_offset: 2.5,
        }
    }
}

/// Opt into a halo on an actor root. It follows the camera fade. Each view
/// admits up to two eligible roots in entity order. A photograph can opt
/// into a frozen copy with [`crate::BillboardCapture::with_glow`].
#[derive(Component, Clone, Copy, Debug)]
pub struct VoxelSelectionGlow {
    /// Radius in physical pixels, limited to 16. Zero disables the effect.
    pub radius: f32,
    /// Straight linear colour. Alpha controls the effect strength.
    pub colour: LinearRgba,
    /// Disable to compare the distance falloff before smoothing.
    pub blur: bool,
}

impl VoxelSelectionGlow {
    /// A single frozen subject uses two 8-byte pages per half-resolution cell.
    pub fn supports_capture(device: &RenderDevice, size: UVec2) -> bool {
        let [w, h] = size.to_array().map(|n| u64::from(n.div_ceil(2)));
        w * h <= device.limits().max_storage_buffer_binding_size / 16
    }

    /// Whether this style requests a visible effect.
    pub fn is_active(self) -> bool {
        self.radius.is_finite()
            && self.radius > 0.
            && self.colour.alpha > 0.
            && self.colour.to_vec4().is_finite()
    }
}

impl Default for VoxelSelectionGlow {
    fn default() -> Self {
        Self {
            radius: 12.,
            colour: Color::srgba(50. / 255., 223. / 255., 250. / 255., 0.75).to_linear(),
            blur: true,
        }
    }
}

/// Opt a 4× MSAA camera into proximity fading. The character and its outlines
/// normally fade from hidden at 15 world units to opaque at 30. Unit-scale
/// models extending past 15 along bind +Z shift up to 20–40 automatically.
/// Add [`crate::VoxelCameraFadeRange`] to set fixed distances for this camera.
/// Other cameras and snapshot captures remain independent.
///
/// For simultaneous fades on a full-target HDR Standard or raster camera,
/// install `bevy_msaa_oit::MsaaOitPlugin` once and add `bevy_msaa_oit::MsaaOit`
/// to that camera. Each character contributes only its nearest surface per
/// sample. With no participating mesh, a single fade skips the shared resolve.
/// Check [`crate::VoxelRenderStatus`] for fallback when storage is insufficient.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct VoxelCameraFade;

/// Prepare private billboard fade pipelines before a live toggle.
/// This alone never changes opacity, schedules ordered blending or reserves
/// surface textures. Pipeline creation is asynchronous.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PrewarmVoxelCameraFade;

/// Fade the visible surface of one character in this camera only.
///
/// Insert on a full-viewport `Camera3d` with 4× MSAA and compute/direct
/// or CPU-counted indirect rendering. Camera proximity multiplies this effect.
/// Remove to return to ordinary opaque rendering. Invalid parameters, missing
/// characters and unsupported views leave the ordinary draw in place.
/// Playback, timing and easing are controlled by the host.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct VoxelSurfaceOpacity {
    /// Root returned by the host.
    #[entities]
    pub character: Entity,
    /// Applied once per winning sample, including the outline.
    pub fade: SurfaceFade,
}

impl VoxelSurfaceOpacity {
    /// Multiply the authored surface alpha by a value in `0..=1`.
    pub const fn uniform(character: Entity, opacity: f32) -> Self {
        Self {
            character,
            fade: SurfaceFade::Uniform(opacity),
        }
    }
}

/// Opacity of an already posed character. All parameters must be finite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SurfaceFade {
    /// Constant multiplier in `0..=1`.
    Uniform(f32),
    /// Sweep upwards in posed model space. Keep the height limits fixed
    /// during motion to avoid shifting the band when a character lifts a foot.
    Sweep {
        /// Increase from 0 (hidden) to 1 (revealed), or decrease to reverse.
        progress: f32,
        /// Lower Y limit in local units.
        bottom: f32,
        /// Upper Y limit, strictly above `bottom`.
        top: f32,
        /// Positive transition width in local units, e.g. `3.0 * (top - bottom)`.
        width: f32,
        /// Extra travel below and above the limits in local units, at least zero.
        padding: f32,
    },
}
/// Fixed world distances for a camera with [`VoxelCameraFade`](crate::VoxelCameraFade).
/// Omit this component for automatic per-model distances. Inserting `default()`
/// explicitly fixes all characters at 15 to 30 world units.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct VoxelCameraFadeRange {
    hidden: f32,
    opaque: f32,
}

impl Default for VoxelCameraFadeRange {
    fn default() -> Self {
        Self {
            hidden: CameraCapsule::HIDDEN,
            opaque: CameraCapsule::OPAQUE,
        }
    }
}

impl VoxelCameraFadeRange {
    pub fn automatic(forward_reach: f32) -> Self {
        let base = Self::default();
        let margin = (forward_reach - base.hidden).clamp(0., 5.);
        Self {
            hidden: base.hidden + margin,
            opaque: base.opaque + 2. * margin,
        }
    }

    /// Returns `None` unless both distances are finite and 0 ≤ hidden < opaque.
    pub fn new(hidden: f32, opaque: f32) -> Option<Self> {
        (hidden >= 0. && hidden < opaque && opaque.is_finite()).then_some(Self { hidden, opaque })
    }

    /// Distances from the bind capsule axis at zero and full opacity.
    pub fn distances(self) -> [f32; 2] {
        [self.hidden, self.opaque]
    }

    pub fn opacity(self, distance: f32) -> f32 {
        let t = ((distance - self.hidden) / (self.opaque - self.hidden)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct CameraCapsule {
    pub start: Vec3,
    pub end: Vec3,
    pub automatic: VoxelCameraFadeRange,
}

impl CameraCapsule {
    pub const HIDDEN: f32 = 15.;
    pub const OPAQUE: f32 = 30.;
    pub const MIDPOINT: f32 = f32::midpoint(Self::HIDDEN, Self::OPAQUE);

    pub fn range(
        self,
        world: &GlobalTransform,
        explicit: Option<&VoxelCameraFadeRange>,
    ) -> VoxelCameraFadeRange {
        if let Some(range) = explicit {
            return *range;
        }
        // The reach is in model units. Only apply a nonzero margin when
        // the transform preserves lengths, including after parent rotation.
        if self.automatic.hidden > Self::HIDDEN {
            let basis = world.affine().matrix3;
            if !(basis.transpose() * basis).abs_diff_eq(bevy::math::Mat3A::IDENTITY, 1e-5) {
                return VoxelCameraFadeRange::default();
            }
        }
        self.automatic
    }

    pub fn distance(self, world: &GlobalTransform, camera: Vec3) -> f32 {
        let start = world.transform_point(self.start);
        let segment = world.transform_point(self.end) - start;
        let delta = camera - start;
        let length = segment.length_squared();
        let t = if length > 0. {
            (delta.dot(segment) / length).clamp(0., 1.)
        } else {
            0.
        };
        (delta - t * segment).length()
    }

    pub fn opacity(distance: f32) -> f32 {
        VoxelCameraFadeRange::default().opacity(distance)
    }
}

use std::sync::atomic::{AtomicBool, Ordering};

/// One render-world camera's record of a draw or composed surface in a single frame.
/// Attach a fresh value at extraction and read it at the next extraction.
/// A queued draw can still be skipped if its buffers or bindings are missing.
#[derive(Component)]
pub struct BillboardCapture {
    pub entity: Entity,
    submitted: AtomicBool,
    pub vertex_only: bool,
    pub outlines: Option<crate::VoxelOutlineSettings>,
    pub glow: Option<crate::VoxelSelectionGlow>,
}

impl BillboardCapture {
    /// Watch the main-world billboard entity on this camera.
    pub fn new(entity: Entity) -> Self {
        Self {
            entity,
            submitted: AtomicBool::new(false),
            vertex_only: false,
            outlines: None,
            glow: None,
        }
    }

    pub fn record(&self, entity: Entity) {
        if self.glow.is_none() && self.entity == entity {
            self.submitted.store(true, Ordering::Relaxed);
        }
    }

    /// Pin a direct capture to vertex skinning even after compute warm-up.
    #[must_use]
    pub fn with_vertex_skinning(mut self) -> Self {
        self.vertex_only = true;
        self
    }

    /// Hold Standard's projected width settings constant while the live view changes.
    #[must_use]
    pub fn with_outlines(mut self, settings: crate::VoxelOutlineSettings) -> Self {
        self.outlines = Some(settings);
        self
    }

    /// Freeze the single subject's glow. A plain draw cannot acknowledge a
    /// requested effect while its compute or presentation pipeline warms up.
    #[must_use]
    pub fn with_glow(mut self, style: crate::VoxelSelectionGlow) -> Self {
        self.glow = style.is_active().then_some(style);
        self
    }

    /// Surface photographs have exactly one subject. A stale catalogue member
    /// or an unrelated camera must never acknowledge the next photograph.
    pub fn record_surface(&self, visible: &bevy::render::view::RenderVisibleEntities, glow: bool) {
        if let Some(draws) = visible.get::<BillboardDraw>()
            && let [(_, main)] = draws.entities_cpu_culling.as_slice()
            && draws.entities_gpu_culling.is_empty()
            && self.entity == main.id()
            && self.glow.is_some() == glow
        {
            self.submitted.store(true, Ordering::Relaxed);
        }
    }

    /// The requested entity was drawn or composed. Readback is separate.
    pub fn submitted(&self, entity: Entity) -> bool {
        self.entity == entity && self.submitted.load(Ordering::Relaxed)
    }
}

use bevy::render::{RenderApp, sync_component::SyncComponent};
impl SyncComponent<RenderApp> for BillboardDraw {
    type Target = BillboardBuffers;
}

#[test]
fn capture_is_specific_to_the_camera_entity_and_frame() {
    let entity = Entity::from_bits(1);
    let other = Entity::from_bits(2);
    let live = BillboardCapture::new(entity);
    let photo = BillboardCapture::new(entity);
    live.record(entity);
    photo.record(other);
    assert!(!photo.submitted(entity));
    photo.record(entity);
    assert!(photo.submitted(entity));
    assert!(!photo.submitted(other));
    assert!(!BillboardCapture::new(entity).submitted(entity));
    let glowing = BillboardCapture::new(entity).with_glow(default());
    glowing.record(entity);
    assert!(!glowing.submitted(entity));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_camera_ranges_override_reach_and_scaled_models_keep_the_baseline() {
        let capsule = CameraCapsule {
            automatic: VoxelCameraFadeRange::automatic(22.5),
            ..default()
        };
        let rotated = GlobalTransform::from_rotation(Quat::from_rotation_y(1.2));
        let scaled = GlobalTransform::from_scale(Vec3::new(1., 2., 1.));
        assert_eq!(capsule.range(&rotated, None).distances(), [20., 40.]);
        assert_eq!(capsule.range(&scaled, None).distances(), [15., 30.]);
        for fixed in [
            VoxelCameraFadeRange::default(),
            VoxelCameraFadeRange::new(10., 24.).unwrap(),
        ] {
            assert_eq!(capsule.range(&rotated, Some(&fixed)), fixed);
            assert_eq!(capsule.range(&scaled, Some(&fixed)), fixed);
        }
    }

    #[test]
    fn camera_range_rejects_invalid_distances_and_preserves_smoothstep() {
        for (lo, hi) in [
            (-1., 2.),
            (3., 3.),
            (3., 2.),
            (f32::NAN, 1.),
            (0., f32::INFINITY),
        ] {
            assert!(VoxelCameraFadeRange::new(lo, hi).is_none());
        }
        let range = VoxelCameraFadeRange::new(0., 16.).unwrap();
        assert_eq!(
            [0., 4., 8., 16., 30.].map(|d| range.opacity(d)),
            [0., 0.15625, 0.5, 1., 1.]
        );
    }

    #[test]
    fn proximity_is_clamped_to_the_transformed_segment() {
        let c = CameraCapsule {
            start: Vec3::Y * 4.,
            end: Vec3::Y * 40.,
            ..default()
        };
        let world = GlobalTransform::from(
            Transform::from_xyz(1., 2., 3.)
                .with_scale(Vec3::splat(2.))
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        );
        for (along, distance) in [(4., 8.), (11., 14.), (40., 20.)] {
            let p = world.transform_point(Vec3::Y * along) + Vec3::Z * distance;
            assert!((c.distance(&world, p) - distance).abs() < 1e-4);
        }
        for (y, d) in [(-4., 8.), (4., 0.), (30., 0.), (54., 14.)] {
            assert_eq!(c.distance(&GlobalTransform::IDENTITY, Vec3::Y * y), d);
        }
        let sphere = CameraCapsule::default();
        assert_eq!(
            sphere.distance(&GlobalTransform::IDENTITY, Vec3::new(3., 4., 0.)),
            5.
        );
        assert_eq!(
            [0., 15., 22.5, 30., 35.].map(CameraCapsule::opacity),
            [0., 0., 0.5, 1., 1.]
        );
    }
}
