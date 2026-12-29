//! Verify per-view growth on held poses and consecutive animation updates.
//! Accept the private offscreen target only after checking the reservation count.
mod continuous;
pub(super) use continuous::compare_overlay;
pub(super) mod mixed;
mod overlap;
use super::*;
use crate::render::test_support::admission::{self as shared, BudgetPolicy, FIXED_POOL_BYTES};
use std::sync::{Arc, OnceLock};
use visibility::admission::{
    Attempt, FrameError, Recovery, Retained, Storage, ViewPool, Work, dense_storage, grow, policy,
};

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

impl SharedBudget {
    fn report_readback(&self, device: &RenderDevice) {
        let (winners, total) = self.current();
        let allocated = device
            .wgpu_device()
            .generate_allocator_report()
            .map(|report| report.total_allocated_bytes);
        eprintln!("readback_bytes,winners={winners},account={total},allocator={allocated:?}");
    }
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
