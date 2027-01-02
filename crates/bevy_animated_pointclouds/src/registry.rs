//! Registration is independent of render devices and shader compilation.
use crate::{
    formats::{
        CloudLayout, DEFORM, PACKED, POSITION, PROJECT, PointFormat, PoseFormat, SKIN, STATIC,
    },
    pool::Lease,
};
use bevy::prelude::*;
use std::{any::TypeId, marker::PhantomData};
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Route {
    Vertex,
    Compute,
    Raster,
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct LayoutId(u16);

pub struct CloudHandle<L>(LayoutId, PhantomData<fn() -> L>);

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
pub struct Descriptor {
    #[cfg(feature = "decoder-probe")]
    pub probe_source: Option<&'static str>,
    pub decoder: &'static str,
    pub deformation: Option<&'static str>,
    pub project: &'static str,
    pub skin: Option<(&'static str, &'static [&'static str])>,
}

impl Descriptor {
    pub fn supports(self, route: Route) -> bool {
        #[cfg(feature = "decoder-probe")]
        if self.probe_source.is_some() {
            return false;
        }
        // The larger matrix page has only been qualified for raster experiments.
        self.skin
            .is_none_or(|(_, flags)| !flags.contains(&"MATRIX32") || route == Route::Raster)
    }

    pub const PACKED17: Self = Self {
        #[cfg(feature = "decoder-probe")]
        probe_source: None,
        decoder: PACKED,
        deformation: Some(DEFORM),
        project: PROJECT,
        skin: Some((SKIN, &["VIEW_BATCH"])),
    };
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("Register new cloud layouts before app finish")]
    Finished,
    #[error("Conflicting layout descriptor")]
    Conflict,
    #[error("Layout does not support the requested rendering route")]
    UnsupportedRoute,
    #[error("Point and pose formats are incompatible")]
    Pair,
    #[error("Missing embedded shader {0}")]
    MissingShader(&'static str),
    #[error("Cloud layout registry is full")]
    Full,
    #[error("Geometry or slot exceeds the bound rig or pose page")]
    Binding,
}

#[derive(Resource, Default, Clone)]
pub struct Registry {
    pub(crate) finished: bool,
    entries: Vec<(TypeId, Descriptor)>,
}
impl Registry {
    pub fn entries(&self) -> impl Iterator<Item = Descriptor> + '_ {
        self.entries.iter().map(|e| e.1)
    }
    pub fn register<L: CloudLayout>(&mut self) -> Result<(), Error> {
        self.register_as::<L>(L::SHADER)
    }
    pub fn register_as<L: CloudLayout>(&mut self, shader: &'static str) -> Result<(), Error> {
        if shader != L::SHADER {
            return Err(Error::Conflict);
        }
        if self.get::<L>().is_some() {
            return Ok(());
        }
        if self.finished {
            return Err(Error::Finished);
        }
        let decoder = L::Point::DECODE_MODULE;
        let deformation = L::Pose::SKIN_MODULE;

        #[cfg(feature = "decoder-probe")]
        if let Some(source) = L::Point::PROBE_SOURCE {
            if decoder.is_empty() || source.trim().is_empty() {
                return Err(Error::MissingShader(decoder));
            }
            // Keep the two-word ABI and the existing 17-matrix deformation.
            // This is a private skinning dispatch, not a camera pipeline.
            if matches!(decoder, PACKED | POSITION | DEFORM | SKIN | STATIC)
                || (
                    size_of::<L::Point>(),
                    deformation,
                    L::Pose::MATRICES,
                    shader,
                ) != (8, Some(DEFORM), 17, SKIN)
            {
                return Err(Error::Pair);
            }
            return self.insert::<L>(Descriptor {
                decoder,
                probe_source: Some(source),
                ..Descriptor::PACKED17
            });
        }
        for path in [Some(decoder), deformation, Some(shader)]
            .into_iter()
            .flatten()
        {
            if !matches!(path, PACKED | POSITION | DEFORM | SKIN | STATIC) {
                return Err(Error::MissingShader(path));
            }
        }
        let contract = (
            decoder,
            size_of::<L::Point>(),
            deformation,
            L::Pose::MATRICES,
            shader,
        );
        let descriptor = match contract {
            (PACKED, 8, Some(DEFORM), 17, SKIN) => Descriptor::PACKED17,
            (PACKED, 8, Some(DEFORM), 32, SKIN) => Descriptor {
                skin: Some((SKIN, &["VIEW_BATCH", "MATRIX32"])),
                ..Descriptor::PACKED17
            },
            (POSITION, 16, None, 0, STATIC) => Descriptor {
                #[cfg(feature = "decoder-probe")]
                probe_source: None,
                decoder,
                deformation,
                project: STATIC,
                skin: None,
            },
            _ => return Err(Error::Pair),
        };
        self.insert::<L>(descriptor)
    }
    fn insert<L: CloudLayout>(&mut self, descriptor: Descriptor) -> Result<(), Error> {
        u16::try_from(self.entries.len()).map_err(|_| Error::Full)?;
        self.entries.push((TypeId::of::<L>(), descriptor));
        Ok(())
    }

    /// Check the whole route before accepting any of its page bindings.
    pub fn for_route<L: CloudLayout>(&self, route: Route) -> Result<CloudHandle<L>, Error> {
        let handle = self.get::<L>().ok_or(Error::Pair)?;
        self.descriptor(handle.id())
            .supports(route)
            .then_some(handle)
            .ok_or(Error::UnsupportedRoute)
    }
    pub fn get<L: CloudLayout>(&self) -> Option<CloudHandle<L>> {
        let index = self
            .entries
            .iter()
            .position(|(ty, _)| *ty == TypeId::of::<L>())?;
        Some(CloudHandle(
            u16::try_from(index).ok().map(LayoutId)?,
            PhantomData,
        ))
    }

    #[doc(hidden)]
    pub fn reverse_for_trial(&mut self) {
        self.entries.reverse();
    }
    pub fn descriptor(&self, id: LayoutId) -> Descriptor {
        self.entries[usize::from(id.0)].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MatrixPose, VoxelPoint8};
    type Vanilla = crate::SkinnedVoxels<17>;
    type Extended = crate::SkinnedVoxels<32>;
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
        assert_eq!(registry.register::<Extended>(), Ok(()));
        assert_eq!(registry.register::<Unsupported>(), Err(Error::Pair));
        assert_eq!(
            registry.register::<Missing>(),
            Err(Error::MissingShader(Missing::SHADER))
        );
        assert!(registry.get::<Missing>().is_none());
        registry.register::<Vanilla>().unwrap();
        assert_eq!(registry.entries().count(), 2);
        let extended = registry.get::<Extended>().unwrap().id();
        assert_ne!(extended, registry.get::<Vanilla>().unwrap().id());
        assert!(
            registry
                .descriptor(extended)
                .skin
                .unwrap()
                .1
                .contains(&"MATRIX32")
        );
    }

    #[derive(TypePath)]
    struct Robot;
    impl CloudLayout for Robot {
        type Point = VoxelPoint8;
        type Pose = MatrixPose<32>;
        const SHADER: &'static str = SKIN;
    }
    #[test]
    fn providers_share_ids_and_failure_is_atomic() {
        use crate::{CloudAppExt, SkinnedVoxels};
        type Alias = (VoxelPoint8, MatrixPose<17>);
        let mut app = App::new();
        app.try_register_cloud_layout::<Alias>()
            .unwrap()
            .try_register_cloud_layout::<SkinnedVoxels<17>>()
            .unwrap()
            .try_register_cloud_layout::<Robot>()
            .unwrap();
        let mut reg = app.world_mut().resource_mut::<Registry>();
        assert_eq!(reg.register_as::<Robot>("other"), Err(Error::Conflict));
        assert_eq!(reg.register::<SkinnedVoxels<0>>(), Err(Error::Pair));
        assert_eq!(reg.register::<SkinnedVoxels<33>>(), Err(Error::Pair));
        assert_eq!(reg.entries().count(), 2);
        let raster = reg.descriptor(reg.get::<Robot>().unwrap().id());
        assert!(raster.supports(Route::Raster));
        assert!(!raster.supports(Route::Vertex));
        assert!(matches!(
            reg.for_route::<Robot>(Route::Vertex),
            Err(Error::UnsupportedRoute)
        ));
        assert!(
            !MatrixPose::<0> {
                slot: 0,
                active: 0,
                bytes: 0
            }
            .accepts(0)
        );
    }
}
