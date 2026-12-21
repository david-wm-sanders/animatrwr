//! Verify per-view growth on held poses and consecutive animation updates.
//! Accept the private offscreen target only after checking the reservation count.
mod continuous;
mod policy;
use super::*;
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

// This is a limit on winner storage (including the tile directory), separate
// from the supervisor's whole-board reserve and the packed compositor output.
const MAX_WINNER_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, PartialEq)]
enum Storage {
    Tiled(sparse::Budget),
    Dense,
}

fn choose(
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
        let bytes_per_tile = u64::from(side * side) * 4 * 16;
        let slots = u32::try_from(available / bytes_per_tile).unwrap_or(u32::MAX);
        if let Some(plan) = sparse::retained_budget(words, side, requested.min(slots), limits) {
            return Some(Storage::Tiled(plan));
        }
    }
    (dense_bytes <= limit.min(binding)).then_some(Storage::Dense)
}

fn grow(used: u32) -> u32 {
    used.saturating_add(used.div_ceil(10))
}

struct ViewPool {
    history: policy::History,
    view: Entity,
    side: u32,
    requested: u32,
    retained: Option<Buffer>,
    retries: usize,
    allocations: usize,
}

impl ViewPool {
    fn new(app: &App, side: u32) -> Self {
        Self::for_view(
            app.sub_app(RenderApp).world().resource::<Route>().view,
            side,
        )
    }

    fn for_view(view: Entity, side: u32) -> Self {
        Self {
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

    fn prepare_storage(&mut self, app: &App, retry: bool) -> Option<(Layout, Scratch)> {
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        assert_eq!(route.view, self.view);
        let view = world.get::<ExtractedView>(self.view)?;
        let device = world.resource::<RenderDevice>();
        let limits = device.limits();
        OutputLayout::Packed.bytes(view.viewport.zw(), &limits)?;
        let mut layout = route.try_layout(app.world(), world, view, u64::MAX)?;
        let words = if retry {
            None
        } else {
            sparse::directory(&mut layout, self.side, &limits)
        };
        if let Some(words) = words {
            // The first directory word holds the reservation counter.
            self.requested = self.history.predict(self.requested, words - 1);
        }
        let plan = choose(
            layout.bytes,
            words,
            self.side,
            self.requested,
            MAX_WINNER_BYTES,
            &limits,
        )?;
        let mut prior = self.retained.take();
        let pool = match plan {
            Storage::Dense => {
                drop(prior.take());
                None
            }
            Storage::Tiled(budget) => {
                if prior
                    .as_ref()
                    .is_some_and(|buffer| buffer.size() != budget.bytes)
                {
                    drop(prior.take());
                }
                if prior.is_none() {
                    self.allocations += 1;
                }
                Some(sparse::Pool::allocate(device, self.side, budget))
            }
        };
        let scratch = Scratch::new(world, &layout, pool, prior);
        Some((layout, scratch))
    }

    fn prepare(&mut self, app: &App, scan: Scan, retry: bool) -> Option<Fixed> {
        let (layout, scratch) = self.prepare_storage(app, retry)?;
        let mut fixed = Fixed::assemble(app, true, OutputLayout::Packed, layout, scratch);
        fixed.gather = Gather::Batched;
        fixed.scan = scan;
        Some(fixed)
    }

    fn accept(&mut self, scratch: &Scratch, used: u32, dense_bytes: u64) -> bool {
        let pool = scratch.pool.as_ref().unwrap();
        if let Some(next) = self.history.observe(pool.capacity, used) {
            self.requested = next;
        }
        if used > pool.capacity {
            self.retries += 1;
            eprintln!(
                "retry,{},{used},{},{dense_bytes}",
                pool.capacity, self.requested
            );
            return false;
        }
        self.retained = Some(scratch.winners.clone());
        true
    }

    // The simulation and camera are held until one complete image is returned.
    // Drop the failed allocation before admitting the one allowed dense retry.
    fn render(&mut self, app: &mut App, camera: Entity, scan: Scan) -> Option<(Vec<u8>, u32)> {
        let mut used = 0;
        for retry in [false, true] {
            let fixed = self.prepare(app, scan, retry)?;
            let render = app.sub_app_mut(RenderApp);
            if fixed.scratch.pool.is_some() {
                render.insert_resource(Demand::default());
            }
            render.insert_resource(fixed);
            let image = screenshot(app, camera);
            let fixed = take(app);
            if fixed.scratch.pool.is_some() {
                let demand = app
                    .sub_app_mut(RenderApp)
                    .world_mut()
                    .remove_resource::<Demand>()?;
                used = demand.0.get().copied().flatten()?;
                if !self.accept(&fixed.scratch, used, fixed.layout.bytes) {
                    continue;
                }
            }
            return Some((image, used));
        }
        None
    }
}

#[test]
fn capacity_respects_directory_device_and_retry_limits() {
    let limits = WgpuLimits {
        max_storage_buffer_binding_size: 8192,
        ..default()
    };
    let plan = |words, bytes| choose(8192, words, 8, grow(2), bytes, &limits);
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
    assert_eq!(choose(8193, None, 8, 1, u64::MAX, &limits), None);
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
        let mut reference = fixture(app, scan, None);
        reference.compact = false;
        app.sub_app_mut(RenderApp).insert_resource(reference);
        let dense = screenshot(app, camera);
        drop(take(app));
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
