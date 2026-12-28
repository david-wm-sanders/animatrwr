//! 9.4F.2. Logical GPU payloads for the supervised stored control.
//! The harness waits for each frame. We can reuse scratch between frames,
//! but two views, or old and replacement pages, can coexist within one.
use crate::render::test_support::admission::{Lease, SHARED_TRANSFER_BYTES, SharedBudget};
use bevy::prelude::{Resource, UVec2, World};

pub(in crate::render) const POOL: u32 = 16 << 20;

#[derive(Resource)]
pub(in crate::render) struct Account {
    pub shared: SharedBudget,
    _transfer: Lease,
}

impl bevy::prelude::FromWorld for Account {
    fn from_world(world: &mut World) -> Self {
        // Hardware views can already have reserved against this device.
        let shared = world
            .get_resource_or_insert_with(SharedBudget::mixed)
            .clone();
        Self {
            _transfer: shared.auxiliary(SHARED_TRANSFER_BYTES).unwrap(),
            shared,
        }
    }
}

pub(in crate::render) struct Grant {
    dense: u64,
    _camera: Lease,
    _output: Lease,
    _producers: Lease,
    _mesh: Lease,
}

// Conservative high water for this fixture's two rectangles. CPU batches
// recycle the same nodes and heads, but keep origins for the entire view.
// Allow one header word per tile even when every batch contains one tile.
fn mesh_bytes(size: UVec2, limits: &wgpu::Limits) -> Option<u64> {
    let tiles = size.x.div_ceil(16).checked_mul(size.y.div_ceil(16))?;
    let heads = 8 + 128 * 8 + u64::from(tiles.min(128)) * 4096;
    let origins = u64::from(tiles) * 12;
    let nodes = u64::from(POOL);
    if tiles == 0
        || limits.max_compute_workgroups_per_dimension < 4 * 128
        || nodes.max(heads) > binding(limits)
        || origins > limits.max_buffer_size
    {
        return None;
    }
    Some(nodes + heads + origins + 4 * 80 + 4)
}

fn binding(limits: &wgpu::Limits) -> u64 {
    limits
        .max_buffer_size
        .min(limits.max_storage_buffer_binding_size)
}

impl Grant {
    pub(in crate::render) fn new(
        shared: &SharedBudget,
        limits: &wgpu::Limits,
        size: UVec2,
        producers: impl IntoIterator<Item = (u64, u64)>,
    ) -> Option<Self> {
        let mesh = mesh_bytes(size, limits)?;
        let pixels = u64::from(size.x) * u64::from(size.y);
        let output = pixels.checked_mul(32)?.checked_add(8)?;
        if output > binding(limits) {
            return None;
        }
        let mut dense = 0_u64;
        let mut other = 0_u64;
        // Stage 8 includes the original depth snapshot. Audit mode also
        // allocates a distinct post-composition depth copy per instance.
        for (winners, total) in producers {
            dense = dense.checked_add(winners)?;
            other = other
                .checked_add(total.checked_sub(winners)?)?
                .checked_add(pixels * 16)?;
        }
        Some(Self {
            dense,
            _producers: shared.stored(size, 0, dense, other)?,
            _camera: shared.camera(size)?,
            _output: shared.auxiliary(output)?,
            _mesh: shared.auxiliary(mesh)?,
        })
    }

    pub(in crate::render) fn pages(
        &self,
        shared: &SharedBudget,
        limits: &wgpu::Limits,
        size: UVec2,
        buffers: [u64; 3],
    ) -> Option<Lease> {
        let mut total = 0_u64;
        for bytes in buffers {
            if bytes > binding(limits) {
                return None;
            }
            total = total.checked_add(bytes)?;
        }
        shared.stored(size, self.dense, total, 0)
    }
}

// The admission checks use the 256 px square two-ghost fixture.
const EXTENT: UVec2 = UVec2::splat(256);

#[test]
fn simultaneous_hardware_and_compute_share_both_ceilings() {
    let limits = wgpu::Limits::default();
    let mesh = mesh_bytes(EXTENT, &limits).unwrap();
    let hardware = |pool: &SharedBudget| pool.hardware_pair(EXTENT, mesh, &limits).unwrap();
    let compute = |pool: &SharedBudget| Grant::new(pool, &limits, EXTENT, [(4 << 20, 8 << 20)]);
    let mut world = World::new();
    let trial = SharedBudget::mixed();
    world.insert_resource(trial.clone());
    let held = hardware(&trial);
    world.init_resource::<Account>();
    let one = trial.current();
    let second = compute(&world.resource::<Account>().shared).unwrap();
    let (w, t) = trial.current();
    assert_eq!(w - one.0, 4 << 20);
    assert_eq!(t - one.1, (8 << 20) + 65536 * (16 + 88 + 32) + 8 + mesh);
    drop((second, held, world));
    assert_eq!(trial.current(), (0, 0));
    let t = t - SHARED_TRANSFER_BYTES;
    let one = (one.0, one.1 - SHARED_TRANSFER_BYTES);
    for pool in [SharedBudget::new(w - 1, t), SharedBudget::new(w, t - 1)] {
        let first = hardware(&pool);
        assert!(compute(&pool).is_none());
        assert_eq!(pool.current(), one);
        drop(first);
        assert!(compute(&pool).is_some());
        assert_eq!(pool.current(), (0, 0));
    }
}

#[test]
fn resize_and_retry_never_borrow_live_bytes() {
    let mut limits = wgpu::Limits::default();
    let pool = SharedBudget::mixed();
    let small = Grant::new(&pool, &limits, EXTENT, []).unwrap();
    let before = pool.current();
    let large = UVec2::new(2560, 1440);
    let grown = Grant::new(&pool, &limits, large, [(300 << 20, 300 << 20)]).unwrap();
    assert!(Grant::new(&pool, &limits, EXTENT, [(300 << 20, 300 << 20)]).is_none());
    drop(grown);
    assert_eq!(pool.current(), before);
    let old = small.pages(&pool, &limits, EXTENT, [8, 24, 2048]).unwrap();
    limits.max_storage_buffer_binding_size = 4095;
    assert!(small.pages(&pool, &limits, EXTENT, [8, 24, 4096]).is_none());
    limits.max_storage_buffer_binding_size = 4096;
    limits.max_buffer_size = 4095;
    assert!(small.pages(&pool, &limits, EXTENT, [8, 24, 4096]).is_none());
    assert_eq!(pool.current().0, 2080);
    limits.max_buffer_size = 4096;
    let next = small.pages(&pool, &limits, EXTENT, [8, 24, 4096]).unwrap();
    assert_eq!(pool.current().0, 2080 + 4128);
    drop(old);
    assert_eq!(pool.current().0, 4128);
    drop((next, small));
    assert_eq!(pool.current(), (0, 0));
}

#[test]
fn reject_invalid_output_and_batch_limits() {
    let mut limits = wgpu::Limits::default();
    let pool = SharedBudget::mixed();
    for size in [UVec2::ZERO, UVec2::splat(u32::MAX)] {
        assert!(Grant::new(&pool, &limits, size, []).is_none());
    }
    limits.max_storage_buffer_binding_size = u64::from(POOL) - 1;
    assert!(Grant::new(&pool, &limits, EXTENT, []).is_none());
    limits.max_storage_buffer_binding_size += 1;
    assert!(Grant::new(&pool, &limits, EXTENT, []).is_some());
    assert!(Grant::new(&pool, &limits, UVec2::splat(1024), []).is_none());
    limits.max_compute_workgroups_per_dimension = 511;
    assert!(Grant::new(&pool, &limits, EXTENT, []).is_none());
    assert_eq!(pool.current(), (0, 0));
}
