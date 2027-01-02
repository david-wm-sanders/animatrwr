//! One typed table per matrix stride. Recycled slots get fresh generations.
use crate::AllocationError;
use bevy::{
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    mesh::MeshTag,
    prelude::*,
    render::storage::ShaderBuffer,
};
pub const MAX_POSE_SLOTS: u32 = 1 << 16;

#[derive(Resource)]
pub struct PoseTable<const N: usize> {
    generations: Vec<u64>,
    serial: u64,
    limit: u32,
    buffer: Option<Handle<ShaderBuffer>>,
    free: Vec<u16>,
    next: u32,
}

impl<const N: usize> Default for PoseTable<N> {
    fn default() -> Self {
        Self {
            generations: Vec::new(),
            serial: 0,
            limit: MAX_POSE_SLOTS,
            buffer: None,
            free: Vec::new(),
            next: 0,
        }
    }
}

// A slot belongs to the character root, never to an individual draw or mesh.
#[derive(Component, Clone, Copy)]
#[component(on_discard = Self::release, clone_behavior = Ignore)]
pub struct PoseSlot<const N: usize>(u16, u64);

impl<const N: usize> PoseSlot<N> {
    pub fn index(self) -> u16 {
        self.0
    }
    pub fn tag(self) -> MeshTag {
        MeshTag::new(u32::from(self.0))
    }
}

impl<const N: usize> PoseTable<N> {
    const STRIDE: u64 = size_of::<[Mat4; N]>() as u64;
    pub fn capacity(&self) -> u32 {
        self.limit
    }
    pub fn len(&self) -> usize {
        self.next as usize
    }
    pub fn is_empty(&self) -> bool {
        self.next == 0
    }
    pub fn buffer(&self) -> Option<&Handle<ShaderBuffer>> {
        self.buffer.as_ref()
    }
    fn live(&self, slot: PoseSlot<N>) -> bool {
        self.generations.get(usize::from(slot.0)) == Some(&slot.1)
    }

    pub fn prepare<'a>(
        &self,
        buffers: &'a mut Assets<ShaderBuffer>,
    ) -> Option<(bevy::asset::AssetMut<'a, ShaderBuffer>, usize)> {
        let mut buffer = buffers.get_mut(self.buffer.as_ref()?)?;
        let count = self.next as usize;
        let initialized = buffer
            .cast_slice::<[Mat4; N]>()
            .map_or(0, <[[Mat4; N]]>::len);
        if initialized < count {
            // Geometric growth must also fit non-power-of-two binding limits.
            let capacity = self.next.next_power_of_two().min(self.limit);
            buffer.resize(u64::from(self.next) * Self::STRIDE);
            buffer.resize_buffer(u64::from(capacity) * Self::STRIDE);
        }

        Some((buffer, initialized))
    }

    pub fn configure_renderer(&mut self, buffer_bytes: u64, binding_bytes: u64) {
        let rows = buffer_bytes.min(binding_bytes) / Self::STRIDE.max(1);
        self.limit = u32::try_from(rows).unwrap_or(u32::MAX).min(MAX_POSE_SLOTS);
    }

    pub fn allocate(
        &mut self,
        buffers: &mut Assets<ShaderBuffer>,
    ) -> Result<(PoseSlot<N>, Handle<ShaderBuffer>), AllocationError> {
        if N == 0 {
            return Err(AllocationError::PoseTableFull { limit: 0 });
        }
        let serial = self
            .serial
            .checked_add(1)
            .ok_or(AllocationError::CounterExhausted)?;
        let index = if let Some(index) = self.free.pop() {
            index
        } else {
            let index = u16::try_from(self.next)
                .ok()
                .filter(|_| self.next < self.limit)
                .ok_or(AllocationError::PoseTableFull { limit: self.limit })?;
            self.next += 1;
            index
        };
        let handle = self.buffer.get_or_insert_with(|| {
            let mut buffer = ShaderBuffer::from(Vec::<Mat4>::new());
            buffer.label = "voxel poses".into();
            buffers.add(buffer)
        });
        self.serial = serial;
        self.generations.resize(self.next as usize, 0);
        self.generations[usize::from(index)] = serial;
        Ok((PoseSlot(index, serial), handle.clone()))
    }
}

impl<const N: usize> PoseSlot<N> {
    fn release(mut world: DeferredWorld, context: HookContext) {
        let Some(&slot) = world.get::<Self>(context.entity) else {
            return;
        };
        let mut table = world.resource_mut::<PoseTable<N>>();
        if !table.live(slot) {
            return;
        }
        let index = slot.0;
        table.generations[usize::from(index)] = 0;
        table.free.push(index);
        if table.free.len() == table.next as usize {
            // Drop the high-water allocation when the last character goes away.
            *table = PoseTable {
                limit: table.limit,
                serial: table.serial,
                ..default()
            };
        }
    }
}

/// Simple authoring path. Active length is independent of storage stride.
#[derive(Component)]
pub struct CloudPose<const N: usize> {
    matrices: [Mat4; N],
    active: usize,
}

#[derive(thiserror::Error, Debug, PartialEq, Eq)]
pub enum PoseError {
    #[error("Invalid active matrix range or non-finite pose")]
    Invalid,
    #[error("Pose slot was recycled or belongs to another source")]
    Stale,
    #[error("Multiple submissions for one pose")]
    Duplicate,
    #[error("Pose page is unavailable")]
    Missing,
}
impl<const N: usize> CloudPose<N> {
    pub fn try_new(matrices: [Mat4; N], active: usize) -> Result<Self, PoseError> {
        if !(1..=N).contains(&active) || !matrices[..active].iter().all(Mat4::is_finite) {
            return Err(PoseError::Invalid);
        }
        Ok(Self { matrices, active })
    }
    pub fn active(&self) -> usize {
        self.active
    }
    pub fn matrices(&self) -> &[Mat4; N] {
        &self.matrices
    }
}

#[derive(Component)]
pub struct ExternalPose<const N: usize>;

pub struct Submission<'a, const N: usize> {
    pub slot: PoseSlot<N>,
    pub pose: &'a CloudPose<N>,
    pub required: u32,
}

impl<const N: usize> PoseTable<N> {
    /// Validate the entire batch before growing or dirtying the destination.
    pub fn submit(
        &self,
        buffers: &mut Assets<ShaderBuffer>,
        batch: &[Submission<'_, N>],
    ) -> Result<usize, PoseError> {
        if batch.is_empty() {
            return Ok(0);
        }
        let mut seen = bevy::platform::collections::HashSet::<u16>::default();
        for item in batch {
            if !self.live(item.slot) {
                return Err(PoseError::Stale);
            }
            if !seen.insert(item.slot.index()) {
                return Err(PoseError::Duplicate);
            }
            if item.pose.active() < item.required as usize {
                return Err(PoseError::Invalid);
            }
        }
        let (mut buffer, _) = self.prepare(buffers).ok_or(PoseError::Missing)?;
        let rows = buffer
            .bypass_change_detection()
            .cast_slice_mut::<[Mat4; N]>()
            .ok_or(PoseError::Missing)?;
        let mut changed = 0;
        for item in batch {
            let target = &mut rows[usize::from(item.slot.index())];
            if target != item.pose.matrices() {
                *target = *item.pose.matrices();
                changed += 1;
            }
        }
        if changed > 0 {
            let _ = buffer.into_inner();
        }
        Ok(changed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_strides_recycling_and_atomic_batches() {
        let mut app = App::new();
        app.init_resource::<PoseTable<17>>();
        let mut assets = Assets::default();
        let world = app.world_mut();
        let (first, _) = world
            .resource_mut::<PoseTable<17>>()
            .allocate(&mut assets)
            .unwrap();
        let actor = world.spawn(first).id();
        world.despawn(actor);
        let mut table = world.resource_mut::<PoseTable<17>>();
        let (slot, h) = table.allocate(&mut assets).unwrap();
        assert_eq!(slot.index(), first.index());
        let pose = CloudPose::try_new([Mat4::IDENTITY; 17], 17).unwrap();
        let item = |slot| Submission {
            slot,
            pose: &pose,
            required: 17,
        };
        assert_eq!(
            table.submit(&mut assets, &[item(slot), item(first)]),
            Err(PoseError::Stale)
        );
        assert_eq!(
            table.submit(&mut assets, &[item(slot), item(slot)]),
            Err(PoseError::Duplicate)
        );
        assert_eq!(table.submit(&mut assets, &[item(slot)]), Ok(1));
        assert_eq!(table.submit(&mut assets, &[item(slot)]), Ok(0));
        assert_eq!(assets.get(&h).unwrap().buffer_size(), 1088);
        let mut large = PoseTable::<32>::default();
        let (other, h2) = large.allocate(&mut assets).unwrap();
        assert_ne!(h.id(), h2.id());
        let pose = CloudPose::try_new([Mat4::IDENTITY; 32], 18).unwrap();
        assert_eq!(
            large.submit(
                &mut assets,
                &[Submission {
                    slot: other,
                    pose: &pose,
                    required: 19
                }]
            ),
            Err(PoseError::Invalid)
        );
        assert_eq!(
            large.submit(
                &mut assets,
                &[Submission {
                    slot: other,
                    pose: &pose,
                    required: 18
                }]
            ),
            Ok(1)
        );
        assert_eq!(assets.get(&h2).unwrap().buffer_size(), 2048);
    }
}
