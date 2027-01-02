use bevy::{reflect::TypePath, render::render_resource::ShaderType};
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, ShaderType, TypePath)]
pub struct VoxelPoint8 {
    pub position_and_bone: u32,
    pub packed_color: u32,
}

impl VoxelPoint8 {
    /// Pack signed coordinates in -256..=255 and a 5-bit joint index with linear RGBA8.
    pub fn try_new(position: [i16; 3], joint: u8, colour: [u8; 4]) -> Option<Self> {
        if joint >= 32 || position.iter().any(|v| !(-256..=255).contains(v)) {
            return None;
        }
        let mut word = u32::from(joint);
        for value in position.into_iter().rev() {
            word = (word << 9) | u32::try_from(value + 256).ok()?;
        }
        Some(Self {
            position_and_bone: word,
            packed_color: u32::from_le_bytes(colour),
        })
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Clamping and rounding quantise each channel to a byte"
)]
pub fn pack_color(rgba: [f32; 4]) -> u32 {
    u32::from_le_bytes(rgba.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8))
}

/// Matches the static projector's vec3 plus one packed linear RGBA8 word.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, TypePath)]
pub struct PositionColour {
    /// Local coordinates in world units.
    pub position: [f32; 3],
    /// Linear R, G, B, A in increasing byte order.
    pub colour: u32,
}
const _: () = assert!(size_of::<PositionColour>() == 16);

pub trait PointFormat: bytemuck::Pod + Send + Sync {
    const DECODE_MODULE: &'static str;
    /// Offline replacement for the packed decoder import. The probe compiles
    /// this in isolation, never in the live renderer's shared module namespace.
    #[cfg(feature = "decoder-probe")]
    const PROBE_SOURCE: Option<&'static str> = None;
    /// Local centre, opaque flag and minimum active pose length.
    fn metadata(&self) -> (bevy::math::Vec3, bool, u32);
}

impl PointFormat for VoxelPoint8 {
    fn metadata(&self) -> (bevy::math::Vec3, bool, u32) {
        let word = self.position_and_bone;
        let pos = [0, 9, 18].map(|shift: u32| i32::from(((word >> shift) & 511) as u16) - 256);
        (
            bevy::math::IVec3::from_array(pos).as_vec3(),
            self.packed_color >> 24 == 255,
            (word >> 27) + 1,
        )
    }
    const DECODE_MODULE: &'static str = PACKED;
}

pub trait PoseFormat {
    #[doc(hidden)]
    fn install(_app: &mut bevy::prelude::App) {}
    const SKIN_MODULE: Option<&'static str>;
    const MATRICES: usize;
    fn accepts(self, required: u32) -> bool;
}

/// A local row in one already selected page. Capacity and active rig length
/// are independent: a rig with 18 bones still consumes a whole 32-matrix row.
#[derive(TypePath)]
pub struct MatrixPose<const N: usize> {
    pub slot: u16,
    pub active: usize,
    pub bytes: u64,
}

impl<const N: usize> MatrixPose<N> {
    pub const CAPACITY: usize = N;
}
impl<const N: usize> PoseFormat for MatrixPose<N> {
    fn install(app: &mut bevy::prelude::App) {
        crate::staging::install::<N>(app);
    }
    const SKIN_MODULE: Option<&'static str> = Some(DEFORM);
    const MATRICES: usize = N;
    fn accepts(self, required: u32) -> bool {
        let stride = size_of::<[bevy::prelude::Mat4; N]>() as u64;
        (1..=N).contains(&self.active)
            && required as usize <= self.active
            && self.bytes.is_multiple_of(stride)
            && u64::from(self.slot) < self.bytes / stride
    }
}

pub trait CloudLayout: Send + Sync + 'static {
    type Point: PointFormat;
    type Pose: PoseFormat;
    const SHADER: &'static str;
}

pub const SKIN: &str = "skin_centres.wesl";
pub(crate) const PACKED: &str = "shaders/formats/voxel8.wesl";
pub(crate) const DEFORM: &str = "shaders/animation/skinning.wesl";
pub(crate) const POSITION: &str = "shaders/formats/position_colour.wesl";
pub(crate) const STATIC: &str = "shaders/raster/project_static.wesl";
pub(crate) const PROJECT: &str = "shaders/raster/compact.wesl";

pub type SkinnedVoxels<const N: usize> = (VoxelPoint8, MatrixPose<N>);
impl<const N: usize> CloudLayout for SkinnedVoxels<N> {
    type Point = VoxelPoint8;
    type Pose = MatrixPose<N>;
    const SHADER: &'static str = SKIN;
}
#[derive(TypePath)]
pub struct NoPose;
impl PoseFormat for NoPose {
    const SKIN_MODULE: Option<&'static str> = None;
    const MATRICES: usize = 0;
    fn accepts(self, required: u32) -> bool {
        required == 0
    }
}
impl PointFormat for PositionColour {
    fn metadata(&self) -> (bevy::math::Vec3, bool, u32) {
        (self.position.into(), self.colour >> 24 == 255, 0)
    }
    const DECODE_MODULE: &'static str = POSITION;
}
pub type StaticCloud = (PositionColour, NoPose);
impl CloudLayout for StaticCloud {
    type Point = PositionColour;
    type Pose = NoPose;
    const SHADER: &'static str = STATIC;
}
