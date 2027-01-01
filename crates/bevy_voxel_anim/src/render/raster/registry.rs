//! Immutable CPU-side layout contracts. Only registration and binding use Rust
//! types. Ultra batches carry a small registry-local index across that boundary.
use crate::{point_buffer::VoxelPoint8, point_pool::Lease};
use bevy::prelude::Resource;
use std::{any::TypeId, marker::PhantomData};

pub(super) trait PointFormat: bytemuck::Pod {
    const INDEXED: bool;
}

impl PointFormat for VoxelPoint8 {
    const INDEXED: bool = true;
}

pub(super) trait PoseFormat {
    const MATRICES: usize;
    fn accepts(self, required: u32) -> bool;
}

/// A local row in one already selected page. Capacity and active rig length
/// are independent: a rig with 18 bones still consumes a whole 32-matrix row.
pub(super) struct MatrixPose<const N: usize> {
    pub slot: u16,
    pub active: usize,
    pub bytes: u64,
}

impl<const N: usize> PoseFormat for MatrixPose<N> {
    const MATRICES: usize = N;
    fn accepts(self, required: u32) -> bool {
        let stride = size_of::<[bevy::prelude::Mat4; N]>() as u64;
        (1..=N).contains(&self.active)
            && required as usize <= self.active
            && self.bytes.is_multiple_of(stride)
            && u64::from(self.slot) < self.bytes / stride
    }
}

pub(super) trait CloudLayout: 'static {
    type Point: PointFormat;
    type Pose: PoseFormat;
    const SHADER: &'static str;
}

pub(super) type Vanilla = (VoxelPoint8, MatrixPose<17>);
const SKIN: &str = "embedded://bevy_voxel_anim/skin_centres.wesl";
const PROJECT: &str = "embedded://bevy_voxel_anim/shaders/raster/compact.wesl";

impl CloudLayout for Vanilla {
    type Point = VoxelPoint8;
    type Pose = MatrixPose<17>;
    const SHADER: &'static str = SKIN;
}

#[cfg(test)]
pub(super) type Extended = (VoxelPoint8, MatrixPose<32>);

#[cfg(test)]
impl CloudLayout for Extended {
    type Point = VoxelPoint8;
    type Pose = MatrixPose<32>;
    const SHADER: &'static str = SKIN;
}

#[cfg(feature = "static-cloud")]
mod fixed {
    use super::super::static_cloud::PositionColour;
    use super::{CloudLayout, PROJECT, PointFormat, PoseFormat};

    pub(crate) struct NoPose;
    impl PoseFormat for NoPose {
        const MATRICES: usize = 0;
        fn accepts(self, required: u32) -> bool {
            required == 0
        }
    }
    impl PointFormat for PositionColour {
        const INDEXED: bool = false;
    }
    pub(crate) type StaticCloud = (PositionColour, NoPose);
    impl CloudLayout for StaticCloud {
        type Point = PositionColour;
        type Pose = NoPose;
        const SHADER: &'static str = PROJECT;
    }
}
#[cfg(feature = "static-cloud")]
pub(super) use fixed::{NoPose, StaticCloud};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct LayoutId(u16);

pub(super) struct CloudHandle<L>(LayoutId, PhantomData<fn() -> L>);

impl<L: CloudLayout> CloudHandle<L> {
    pub fn bind(&self, geometry: &Lease<L::Point>, pose: L::Pose) -> Result<LayoutId, Error> {
        pose.accepts(geometry.required_matrices())
            .then_some(self.0)
            .ok_or(Error::Binding)
    }

    pub fn id(&self) -> LayoutId {
        self.0
    }
}

#[derive(Clone, Copy)]
pub(super) struct Descriptor {
    pub skin: Option<(&'static str, &'static [&'static str])>,
}

impl Descriptor {
    pub const VANILLA: Self = Self {
        skin: Some((SKIN, &["VIEW_BATCH"])),
    };
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub(super) enum Error {
    #[error("Cloud layout already registered")]
    Duplicate,
    #[error("Point and pose formats are incompatible")]
    Pair,
    #[error("Missing embedded shader {0}")]
    MissingShader(&'static str),
    #[error("Cloud layout registry is full")]
    Full,
    #[error("Geometry or slot exceeds the bound rig or pose page")]
    Binding,
}

/// This trial accepts the two existing embedded entry modules only. 3F
/// will address host-provided modules. Never load a speculative asset path.
#[derive(Resource, Default)]
pub(super) struct Registry(Vec<(TypeId, Descriptor)>);

impl Registry {
    pub fn builtins() -> Self {
        let mut registry = Self::default();
        registry.install::<Vanilla>();
        #[cfg(test)]
        registry.install::<Extended>();
        #[cfg(feature = "static-cloud")]
        registry.install::<StaticCloud>();
        registry
    }

    fn install<L: CloudLayout>(&mut self) {
        if let Err(error) = self.register::<L>() {
            bevy::log::error!("Failed to register {}: {error}", std::any::type_name::<L>());
        }
    }

    fn register<L: CloudLayout>(&mut self) -> Result<(), Error> {
        if self.get::<L>().is_some() {
            return Err(Error::Duplicate);
        }
        let shader = L::SHADER;
        if !matches!(shader, SKIN | PROJECT) {
            return Err(Error::MissingShader(shader));
        }
        let descriptor = match (
            L::Point::INDEXED,
            size_of::<L::Point>(),
            L::Pose::MATRICES,
            shader,
        ) {
            (true, 8, 17, SKIN) => Descriptor::VANILLA,
            (true, 8, 32, SKIN) => Descriptor {
                skin: Some((SKIN, &["VIEW_BATCH", "MATRIX32"])),
            },
            (false, 16, 0, PROJECT) => Descriptor { skin: None },
            _ => return Err(Error::Pair),
        };
        u16::try_from(self.0.len()).map_err(|_| Error::Full)?;
        self.0.push((TypeId::of::<L>(), descriptor));
        Ok(())
    }

    pub fn get<L: CloudLayout>(&self) -> Option<CloudHandle<L>> {
        let index = self.0.iter().position(|(ty, _)| *ty == TypeId::of::<L>())?;
        Some(CloudHandle(
            u16::try_from(index).ok().map(LayoutId)?,
            PhantomData,
        ))
    }

    pub fn descriptor(&self, id: LayoutId) -> Descriptor {
        self.0[usize::from(id.0)].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point_pool::{
        PointPool, Uploads,
        tests::{pending_ranges, point},
    };
    use bevy::asset::Assets;

    struct Unsupported;
    impl CloudLayout for Unsupported {
        type Point = VoxelPoint8;
        type Pose = MatrixPose<64>;
        const SHADER: &'static str = SKIN;
    }

    struct Missing;
    impl CloudLayout for Missing {
        type Point = VoxelPoint8;
        type Pose = MatrixPose<17>;
        const SHADER: &'static str = "embedded://missing.wesl";
    }

    #[test]
    fn failed_registration_consumes_no_ids() {
        let mut registry = Registry::default();
        registry.register::<Extended>().unwrap();
        assert_eq!(registry.register::<Extended>(), Err(Error::Duplicate));
        assert_eq!(registry.register::<Unsupported>(), Err(Error::Pair));
        assert_eq!(
            registry.register::<Missing>(),
            Err(Error::MissingShader(Missing::SHADER))
        );
        assert!(registry.get::<Missing>().is_none());
        registry.register::<Vanilla>().unwrap();
        assert_eq!(registry.get::<Vanilla>().unwrap().id(), LayoutId(1));
        let extended = registry.get::<Extended>().unwrap().id();
        assert_eq!(extended, LayoutId(0));
        assert!(
            registry
                .descriptor(extended)
                .skin
                .unwrap()
                .1
                .contains(&"MATRIX32")
        );
    }

    #[test]
    fn two_layouts_share_one_upload_and_check_the_active_rig() {
        let registry = Registry::builtins();
        let small = registry.get::<Vanilla>().unwrap();
        let large = registry.get::<Extended>().unwrap();
        let mut pool = PointPool::default();
        let mut assets = Assets::default();
        let mut tip = point(1);
        tip.bone_index = 16;
        let range = pool.allocate(&[tip, point(0)], &mut assets).unwrap();
        let mut uploads = Uploads::default();
        uploads.collect(&pool);
        let compact = small
            .bind(
                &range,
                MatrixPose {
                    slot: 0,
                    active: 17,
                    bytes: 1088,
                },
            )
            .unwrap();
        let bind = |slot, active, bytes| {
            large.bind(
                &range,
                MatrixPose {
                    slot,
                    active,
                    bytes,
                },
            )
        };
        assert_ne!(compact, bind(1, 18, 4096).unwrap());
        assert_eq!(bind(1, 16, 4096), Err(Error::Binding));
        assert_eq!(bind(1, 33, 4096), Err(Error::Binding));
        assert_eq!(bind(2, 32, 4096), Err(Error::Binding));
        assert_eq!(bind(0, 32, 2049), Err(Error::Binding));
        uploads.collect(&pool);
        assert_eq!(assets.len(), 1);
        assert_eq!(pending_ranges(&uploads), &[range]);
    }
}
