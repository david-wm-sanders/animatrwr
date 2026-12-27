//! Verify per-view growth on held poses and consecutive animation updates.
//! Accept the private offscreen target only after checking the reservation count.
mod continuous;
pub(super) use continuous::compare_overlay;
mod limits;
pub(super) mod mixed;
mod overlap;
mod policy;
mod recovery;
use recovery::{Attempt, FrameError, Recovery};
pub(crate) mod shared;
use super::*;
pub(in super::super) use shared::SharedBudget;
use shared::Work;
use std::sync::{Arc, OnceLock};

// Share the encoder and the harness's existing submission-completion wait.
// A missing or failed mapping must never count as an empty frame.
#[derive(Resource, Default)]
pub(in super::super) struct Demand(Arc<OnceLock<Option<u32>>>);

impl Demand {
    pub(in super::super) fn record(
        &self,
        device: &RenderDevice,
        encoder: &mut CommandEncoder,
        pool: &sparse::Pool,
    ) {
        // A screenshot can take several updates of the same frozen pose.
        if self.0.get().is_some() {
            return;
        }
        let staging = device.create_buffer(&BufferDescriptor {
            label: Some("3E occupied tiles"),
            size: 4,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(&pool.slots, 0, &staging, 0, 4);
        let result = self.0.clone();
        let read = staging.clone();
        encoder.map_buffer_on_submit(&staging, MapMode::Read, .., move |status| {
            let count = status.ok().and_then(|()| {
                let bytes = read.slice(..).get_mapped_range().ok()?;
                Some(bytemuck::pod_read_unaligned::<u32>(&bytes))
            });
            if count.is_some() {
                read.unmap();
            }
            result.set(count).unwrap();
        });
    }
}

// The control keeps its original supervisor estimates. Larger ceilings
// require an explicit trial and never determine the starting allocation.
const FIXED_POOL_BYTES: u64 = 256 * 1024 * 1024;
const FIXED_RECOVERY_BYTES: u64 = 2 * FIXED_POOL_BYTES;

#[derive(Clone, Copy)]
enum BudgetPolicy {
    Fixed,
    ResolutionAware,
}

impl BudgetPolicy {
    // Use physical area so rotating a viewport cannot change its budget.
    // Both dimensions are u32, so their product always fits in u64.
    fn pool_bytes(self, size: UVec2) -> u64 {
        let pixels = u64::from(size.x) * u64::from(size.y);
        match self {
            Self::Fixed => FIXED_POOL_BYTES,
            Self::ResolutionAware if pixels <= 1920 * 1080 => FIXED_POOL_BYTES,
            Self::ResolutionAware if pixels <= 2560 * 1440 => 2 * FIXED_POOL_BYTES,
            Self::ResolutionAware => 4 * FIXED_POOL_BYTES,
        }
    }

    // Only a failed reservation can use this temporary dense buffer.
    fn recovery_bytes(self, size: UVec2) -> u64 {
        2 * self.pool_bytes(size)
    }
}

#[derive(Debug, PartialEq)]
enum Storage {
    Tiled(sparse::Budget),
    Dense,
}

fn choose(
    format: WinnerFormat,
    dense_bytes: u64,
    words: Option<u32>,
    side: u32,
    requested: u32,
    limit: u64,
    limits: &WgpuLimits,
) -> Option<Storage> {
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    if let Some(words) = words
        && matches!(side, 4 | 8)
    {
        let available = limit.saturating_sub(u64::from(words) * 4).min(binding);
        let bytes_per_tile = u64::from(side * side) * 4 * format.stride();
        let slots = u32::try_from(available / bytes_per_tile).unwrap_or(u32::MAX);
        if let Some(plan) =
            sparse::retained_budget(words, side, requested.min(slots), format, limits)
        {
            return Some(Storage::Tiled(plan));
        }
    }
    dense_storage(dense_bytes, limit, limits)
}

fn dense_storage(bytes: u64, limit: u64, limits: &WgpuLimits) -> Option<Storage> {
    (bytes <= limit
        && bytes <= limits.max_storage_buffer_binding_size
        && bytes <= limits.max_buffer_size)
        .then_some(Storage::Dense)
}

fn grow(used: u32) -> u32 {
    used.saturating_add(used.div_ceil(10))
}

struct Retained {
    buffer: Buffer,
    lease: shared::Lease,
}

struct ViewPool {
    camera: Option<shared::Lease>,
    budget: BudgetPolicy,
    recovery: Recovery,
    format: WinnerFormat,
    history: policy::History,
    view: Entity,
    side: u32,
    requested: u32,
    retained: Option<Retained>,
    retries: usize,
    allocations: usize,
}

impl ViewPool {
    fn new(app: &App, side: u32) -> Self {
        let world = app.sub_app(RenderApp).world();
        let view = world.resource::<Route>().view;
        let viewport = world.get::<ExtractedView>(view).unwrap().viewport.zw();
        let mut pool = Self::for_view(view, side);
        pool.camera = Some(
            world
                .resource::<SharedBudget>()
                .camera(viewport)
                .expect("camera budget"),
        );
        pool
    }

    // Keep the old target charged through the harness's completed resize
    // updates. Refuse an unaffordable replacement before changing the view.
    fn resize(&mut self, app: &mut App, camera: Entity, size: UVec2) {
        let next = app
            .sub_app(RenderApp)
            .world()
            .resource::<SharedBudget>()
            .camera(size)
            .expect("camera replacement budget");
        resize_view(app, camera, size);
        self.camera = Some(next);
    }

    fn for_view(view: Entity, side: u32) -> Self {
        Self {
            camera: None,
            budget: BudgetPolicy::Fixed,
            recovery: Recovery::SparseFirst,
            format: WinnerFormat::Shaded,
            history: policy::History::default(),
            view,
            side,
            // Deliberately exercise recovery on the opening frame without
            // a synchronous calibration pass or a model-specific estimate.
            requested: 1,
            retained: None,
            retries: 0,
            allocations: 0,
        }
    }

    // Plan the opening gather or an explicitly dense diagnostic control.
    fn plan(&mut self, layout: &mut Layout, limits: &WgpuLimits, dense: bool) -> Option<Storage> {
        OutputLayout::Packed.bytes(layout.size, limits)?;
        if layout.format == WinnerFormat::DepthOwner && !compact::supported(limits) {
            return None;
        }
        if dense {
            return dense_storage(
                layout.bytes,
                self.budget.recovery_bytes(layout.size),
                limits,
            );
        }
        let words = sparse::directory(layout, self.side, limits);
        if let Some(words) = words {
            // The first directory word holds the reservation counter.
            self.requested = self.history.predict(self.requested, words - 1);
        }
        choose(
            layout.format,
            layout.bytes,
            words,
            self.side,
            self.requested,
            self.budget.pool_bytes(layout.size),
            limits,
        )
    }

    fn prepare_storage(
        &mut self,
        app: &App,
        attempt: Attempt,
        work: Work<'_>,
    ) -> Result<(Layout, Scratch, shared::Grant), FrameError> {
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        assert_eq!(route.view, self.view);
        let view = world
            .get::<ExtractedView>(self.view)
            .ok_or(FrameError::Unsupported)?;
        let device = world.resource::<RenderDevice>();
        let mut layout = route
            .try_layout(app.world(), world, view, self.format, u64::MAX)
            .ok_or(FrameError::Unsupported)?;
        let shared = world.resource::<SharedBudget>();
        let (plan, grant) = if let Attempt::Replay(used) = attempt {
            let admitted = self.replay(&mut layout, &device.limits(), shared, work, used)?;
            eprintln!("replay,{used},{:?}", admitted.0);
            admitted
        } else {
            let plan = self
                .plan(
                    &mut layout,
                    &device.limits(),
                    attempt == Attempt::DenseControl,
                )
                .ok_or(FrameError::Unsupported)?;
            let grant = shared
                .admit(
                    &layout,
                    &plan,
                    work,
                    self.retained.as_ref().map(|held| &held.lease),
                )
                .ok_or(FrameError::Unsupported)?;
            (plan, grant)
        };
        let prior = self
            .retained
            .take()
            .filter(|_| grant.reuse)
            .map(|held| held.buffer);
        let pool = match plan {
            Storage::Dense => None,
            Storage::Tiled(budget) => {
                if prior.is_none() {
                    self.allocations += 1;
                }
                Some(sparse::Pool::allocate(device, self.side, budget))
            }
        };
        let retained = match work {
            Work::Retained(_, pair) => Some(pair),
            _ => None,
        };
        let scratch = Scratch::with_atlas(world, &layout, pool, prior, retained);
        Ok((layout, scratch, grant))
    }

    fn prepare(
        &mut self,
        app: &App,
        scan: Scan,
        attempt: Attempt,
    ) -> Result<(Fixed, shared::Grant), FrameError> {
        let (layout, scratch, grant) =
            self.prepare_storage(app, attempt, Work::Screenshot(scan))?;
        let mut fixed = Fixed::assemble(app, true, OutputLayout::Packed, layout, scratch);
        fixed.gather = Gather::Batched;
        fixed.scan = scan;
        Ok((fixed, grant))
    }

    fn accept(
        &mut self,
        attempt: Attempt,
        pool: &sparse::Pool,
        winners: &Buffer,
        used: u32,
        grant: &shared::Grant,
    ) -> Result<(), FrameError> {
        let result = attempt.check(used, pool.capacity, pool.slots.size() / 4 - 1);
        if matches!(result, Err(FrameError::Overflow(_))) && attempt == Attempt::Initial {
            self.requested = self
                .history
                .observe(pool.capacity, used)
                .expect("overflow requests growth");
        }
        result?;
        // Do not immediately request rejected headroom on the next frame.
        if matches!(attempt, Attempt::Replay(_)) {
            self.requested = pool.capacity;
        }
        if let Some(next) = self.history.observe(pool.capacity, used) {
            self.requested = next;
        }
        self.retained = Some(Retained {
            buffer: winners.clone(),
            lease: grant.winner.clone(),
        });
        Ok(())
    }

    // Only a complete private capture can escape the frozen screenshot trial.
    fn render(
        &mut self,
        app: &mut App,
        camera: Entity,
        scan: Scan,
    ) -> Result<(Vec<u8>, u32), FrameError> {
        self.recover(|view, attempt| {
            let (fixed, grant) = view.prepare(app, scan, attempt)?;
            let render = app.sub_app_mut(RenderApp);
            if fixed.scratch.pool.is_some() {
                render.insert_resource(Demand::default());
            }
            render.insert_resource(fixed);
            let image = screenshot(app, camera);
            let fixed = take(app);
            let used = if let Some(pool) = &fixed.scratch.pool {
                let count = app
                    .sub_app_mut(RenderApp)
                    .world_mut()
                    .remove_resource::<Demand>()
                    .and_then(|d| d.0.get().copied().flatten())
                    .ok_or(FrameError::MissingCount)?;
                view.accept(attempt, pool, &fixed.scratch.winners, count, &grant)?;
                count
            } else if let Attempt::Replay(count) = attempt {
                count
            } else {
                0
            };
            Ok((image, used))
        })
    }
}

#[test]
fn capacity_respects_directory_device_and_retry_limits() {
    let limits = WgpuLimits {
        max_storage_buffer_binding_size: 8192,
        ..default()
    };
    let plan = |words, bytes| {
        choose(
            WinnerFormat::Shaded,
            8192,
            words,
            8,
            grow(2),
            bytes,
            &limits,
        )
    };
    // Three directory entries plus the counter cost 16 bytes.
    assert!(matches!(
        plan(Some(4), 8208),
        Some(Storage::Tiled(sparse::Budget { capacity: 2, .. }))
    ));
    assert!(matches!(
        plan(Some(4), 8207),
        Some(Storage::Tiled(sparse::Budget { capacity: 1, .. }))
    ));
    assert_eq!(plan(None, 8192), Some(Storage::Dense));
    assert_eq!(plan(None, 8191), None);
    assert_eq!(plan(Some(4), 4111), None);
    assert!(matches!(
        plan(Some(2), 8208),
        Some(Storage::Tiled(sparse::Budget { capacity: 2, .. }))
    ));
    assert_eq!(
        choose(WinnerFormat::Shaded, 8193, None, 8, 1, u64::MAX, &limits),
        None
    );
    assert_eq!(grow(3569), 3926);
    assert_eq!(grow(u32::MAX), u32::MAX);
}

#[test]
#[ignore = "requires supervision, High, vanilla assets and a linear camera"]
fn recover_moving_tiles() {
    let mut state = None;
    visit_poses(|app, camera, grid, tile| {
        let view = state.get_or_insert_with(|| ViewPool::new(app, tile));
        let scan = scene_scan(grid);
        let retries = view.retries;
        let (image, used) = view
            .render(app, camera, scan)
            .expect("unsupported surface frame");
        assert!(used > 0);
        let world = app.sub_app(RenderApp).world();
        let layout = world.resource::<Route>().layout(
            app.world(),
            world,
            world.get::<ExtractedView>(view.view).unwrap(),
        );
        let reference_budget = world
            .resource::<SharedBudget>()
            .admit(&layout, &Storage::Dense, Work::Screenshot(scan), None)
            .expect("reference budget");
        let reference = fixture(app, scan, None);
        app.sub_app_mut(RenderApp).insert_resource(reference);
        let dense = screenshot(app, camera);
        drop(take(app));
        drop(reference_budget);
        identical(&dense, &image);
        // A repeated cut should now use the larger sparse buffer successfully.
        if view.retries > retries {
            let (repeated, count) = view.render(app, camera, scan).unwrap();
            assert_eq!(view.retries, retries + 1);
            assert_eq!(used, count);
            identical(&dense, &repeated);
        }
        used
    });
    let view = state.unwrap();
    assert!(view.retries > 0);
    assert_eq!(
        view.allocations,
        1 + view.retries,
        "pool churn without overflow"
    );
    eprintln!(
        "recovery,retries={},allocations={}",
        view.retries, view.allocations
    );
}
