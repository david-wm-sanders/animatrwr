//! Plan 37. Admit the full two-cloud fixture using the same view and
//! render-world limits as continuous playback. No allocation on the GPU.
use super::*;

pub(crate) struct MixedView {
    targets: MixedTargets,
    _clouds: Grant,
    _mesh: Lease,
}

impl MixedView {
    // Consume the frame. Moving only its targets would leave the other
    // leases alive in the caller until the end of that scope.
    pub fn finish(self) -> MixedTargets {
        self.targets
    }
}

// After the last GPU consumer, the camera and output can outlive
// the per-frame lists and cloud scratch. Replacement can be staged.
pub struct MixedTargets {
    _camera: Lease,
    pub output: Lease,
}

#[test]
fn mixed_view_and_pending_frame_share_both_limits() {
    let limits = WgpuLimits::default();
    let hardware = |pool: &SharedBudget| {
        pool.hardware_pair(UVec2::splat(256), 16 << 20, &limits)
            .unwrap()
    };
    let frame = |pool: &SharedBudget| pool.reserve_frame(4 << 20, 2048, 8 << 20, None);
    let probe = SharedBudget::mixed();
    let view = hardware(&probe);
    let pending = frame(&probe).unwrap();
    let (winners, total) = probe.current();
    drop((pending, view));
    assert_eq!(probe.current(), (0, 0));

    for pool in [
        SharedBudget::new(winners - 1, total),
        SharedBudget::new(winners, total - 1),
    ] {
        let held = hardware(&pool);
        let before = pool.current();
        assert!(frame(&pool).is_none());
        assert_eq!(pool.current(), before);
        drop(held);
        assert!(frame(&pool).is_some());
        assert_eq!(pool.current(), (0, 0));
    }
}

impl SharedBudget {
    pub(crate) fn hardware_pair(
        &self,
        size: UVec2,
        mesh_bytes: u64,
        limits: &WgpuLimits,
    ) -> Option<MixedView> {
        self.mixed_view(size, WinnerFormat::DepthOwner, mesh_bytes, limits)
    }

    pub fn mixed_view(
        &self,
        size: UVec2,
        format: WinnerFormat,
        mesh_bytes: u64,
        limits: &WgpuLimits,
    ) -> Option<MixedView> {
        let tile_side = Scan::Tile8.side();
        let screen = URect::from_corners(UVec2::ZERO, size);
        let mut layout = pack_for([screen; 2].into_iter(), size, u64::MAX, format)?;
        if !layout.fits(limits)
            || limits.max_storage_buffers_per_shader_stage < 8
            || limits.max_bindings_per_bind_group < 14
        {
            return None;
        }
        let mut view = ViewPool::for_view(Entity::PLACEHOLDER, tile_side);
        view.format = format;
        view.budget = BudgetPolicy::ResolutionAware;
        let tiles = size
            .x
            .div_ceil(tile_side)
            .checked_mul(size.y.div_ceil(tile_side))?
            .checked_mul(2)?;
        view.requested = tiles;
        let storage = view.plan(&mut layout, limits, false)?;
        // Real motion can grow or recover from an undersized pool. Both
        // clouds cover every tile here, so a smaller grant cannot succeed.
        if !matches!(&storage, Storage::Tiled(pool) if pool.capacity == tiles) {
            return None;
        }
        Some(MixedView {
            targets: MixedTargets {
                _camera: self.camera(size)?,
                output: self.packed_output(size, limits)?,
            },
            _clouds: self.admit(&layout, &storage, Work::Readback(Scan::Tile8), None)?,
            _mesh: self.auxiliary(mesh_bytes)?,
        })
    }
}
