//! Check both paths against one extraction, before advancing the simulation.
//! The synchronous readbacks are for parity only. Never time them as playback.
mod budgets;
pub(in super::super) use budgets::compare_overlay;
mod decode;
mod resize;
mod retention;
mod returns;
use crate::render::surface::tests::readback::stream;

struct Comparison {
    owners: blake3::Hash,
    overlay: blake3::Hash,
}
use super::policy::Policy;
use super::*;
use crate::components::AnimationPlayer;

struct Pipelines {
    reader: std::cell::OnceCell<(readback::Reader, shared::Lease)>,
    regional: bool,
    list_scan: Option<Scan>,
    dense: Compositor,
    tiled: Compositor,
    _output: shared::Lease,
}

impl Pipelines {
    fn new(app: &App, size: UVec2, tile: u32) -> Self {
        let world = app.sub_app(RenderApp).world();
        let device = world.resource::<RenderDevice>();
        let output = world
            .resource::<SharedBudget>()
            .packed_output(size, &device.limits())
            .expect("packed output budget");
        // Both kernels serve the same serial view. A failed gather never
        // composes, and each successful result is consumed before reuse.
        let dense = Compositor::build(app, Some(size), OutputLayout::Packed, 1);
        let tiled = Compositor::with_trial(device, dense.trial.clone(), OutputLayout::Packed, tile);
        Self {
            _output: output,
            reader: default(),
            regional: false,
            list_scan: None,
            dense,
            tiled,
        }
    }

    fn output(&self) -> &Buffer {
        debug_assert!(Arc::ptr_eq(&self.dense.trial, &self.tiled.trial));
        &self.dense.trial.output
    }

    fn for_scratch(&self, scratch: &Scratch) -> &Compositor {
        if scratch.pool.is_some() {
            &self.tiled
        } else {
            &self.dense
        }
    }

    fn gather(&self, frame: &Frame) -> Option<u32> {
        let device = frame.world.resource::<RenderDevice>();
        let mut encoder = device.create_command_encoder(&default());
        let pipeline = self.for_scratch(frame.scratch);
        frame.gather(&mut encoder, pipeline, Gather::Batched, None, None);
        let demand = Demand::default();
        if let Some(pool) = &frame.scratch.pool {
            demand.record(device, &mut encoder, pool);
        }
        frame
            .world
            .resource::<RenderQueue>()
            .submit([encoder.finish()]);
        device
            .poll(driver::readback_wait())
            .expect("motion gather timed out");
        demand.0.get().copied().flatten()
    }

    fn compose(
        &self,
        world: &World,
        scratch: &Scratch,
        directory: Option<(Scan, &tiles::Uploaded)>,
    ) {
        let pipeline = self.for_scratch(scratch);
        let device = world.resource::<RenderDevice>();
        let mut encoder = device.create_command_encoder(&default());
        pipeline.compose(world, &mut encoder, scratch, true, directory, None);
        world.resource::<RenderQueue>().submit([encoder.finish()]);
    }

    fn reader(&self, world: &World) -> &readback::Reader {
        &self
            .reader
            .get_or_init(|| {
                let charge = world
                    .resource::<SharedBudget>()
                    .auxiliary(readback::LIMIT)
                    .expect("verification staging budget");
                (readback::Reader::new(world, readback::LIMIT), charge)
            })
            .0
    }

    fn inspect(
        &self,
        world: &World,
        layout: &Layout,
        scratch: &Scratch,
        scan: Scan,
        check_tie: bool,
    ) -> (stream::Samples, blake3::Hash) {
        // Composition overwrites owner IDs with links. Complete every
        // chunk of the unsorted comparison before submitting that work.
        let reader = self.reader(world);
        world
            .resource::<SharedBudget>()
            .report_readback(world.resource());
        let winners = if let Some(pool) = &scratch.pool {
            let slots = reader.values::<u32>(world, &pool.slots, pool.slots.size());
            assert!(slots[0] <= pool.capacity);
            stream::Samples::tiled(reader, world, layout, &scratch.winners, pool.side, &slots)
        } else {
            stream::Samples::dense(reader, world, layout, &scratch.winners, check_tie)
        };
        let device = world.resource::<RenderDevice>();
        let bins = scan.directory(device, layout);
        let directory = bins.as_ref().map(|b| b.upload(device));
        assert_eq!(directory.is_some(), scan != Scan::Full);
        self.compose(
            world,
            scratch,
            directory.as_ref().map(|buffer| (scan, buffer)),
        );
        let output = self.output();
        // The overlay read waits for the preceding composition as well.
        let mask = bins.as_ref().filter(|_| scan == Scan::Masked16);
        let region = scratch.dispatch.as_ref().map(|d| d.pixels);
        (
            winners,
            stream::overlay(reader, world, output, layout.size, mask, region),
        )
    }

    fn effects(app: &App) -> Vec<SurfaceFade> {
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        assert_eq!(world.resource::<DrawGroups>().atlas_view, Some(route.view));
        route
            .draws
            .iter()
            .map(|(draw, _)| {
                app.world()
                    .get::<Effect>(root(app.world(), world, *draw))
                    .unwrap()
                    .0
            })
            .collect()
    }

    fn collect(
        &self,
        app: &App,
        pool: &mut ViewPool,
        fades: &[SurfaceFade],
        trace: Option<u8>,
        work: Work<'_>,
    ) -> Collected {
        let mut prepare = std::time::Duration::ZERO;
        pool.recover(|pool, attempt| {
            let retry = matches!(attempt, Attempt::Replay(_));
            let start = Instant::now();
            let (layout, scratch, grant) = pool.prepare_storage(app, attempt, work)?;
            prepare += start.elapsed();
            let demand = self.gather(&Frame {
                world: app.sub_app(RenderApp).world(),
                layout: &layout,
                scratch: &scratch,
                fades,
                audit: None,
            });
            if let Some(step) = trace {
                eprintln!(
                    "gather,{step},{retry},{},{}",
                    start.elapsed().as_micros(),
                    layout.bytes
                );
            }
            let used = if let Some(tiles) = &scratch.pool {
                let count = demand.ok_or(FrameError::MissingCount)?;
                pool.accept(attempt, tiles, &scratch.winners, count, &grant)?;
                count
            } else if let Attempt::Replay(count) = attempt {
                count
            } else {
                0
            };
            Ok(Collected {
                layout,
                scratch,
                grant,
                used,
                retry,
                prepare,
            })
        })
        .expect("incomplete surface frame")
    }

    fn check(&self, app: &App, pool: &mut ViewPool, step: u8) -> blake3::Hash {
        self.compare(app, pool, &Self::effects(app), Some(step), Scan::Full)
    }

    fn compare(
        &self,
        app: &App,
        pool: &mut ViewPool,
        fades: &[SurfaceFade],
        step: Option<u8>,
        scan: Scan,
    ) -> blake3::Hash {
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        // Include the reader in admission even on the first gather.
        self.reader(world);
        let Collected {
            grant,
            layout,
            mut scratch,
            used,
            retry,
            ..
        } = self.collect(
            app,
            pool,
            fades,
            step,
            Work::Readback(self.list_scan.unwrap_or(scan)),
        );
        if self.regional && scratch.pool.is_some() {
            scratch.dispatch = Dispatch::new(world.resource(), &layout, layout.bounds());
            eprintln!(
                "regional_pose,{:?}",
                scratch.dispatch.as_ref().map(|d| d.groups)
            );
        }
        let scan = if scratch.pool.is_some() {
            self.list_scan.unwrap_or(scan)
        } else {
            scan
        };
        let actual = {
            let (samples, overlay) = self.inspect(world, &layout, &scratch, scan, false);
            Comparison {
                owners: samples.digest(&layout),
                overlay,
            }
        };
        // inspect waits for the last readback. Only the accepted winner
        // can remain charged while the independent dense control runs.
        drop(scratch);
        drop(grant);
        let view = world.get::<ExtractedView>(route.view).unwrap();
        let layout = route.layout(app.world(), world, view);
        // The independent dense verification readback can be larger than
        // the retained sparse pool. Apply the same limits as a dense retry.
        assert_eq!(
            dense_storage(
                layout.bytes,
                pool.budget.recovery_bytes(layout.size),
                &world.resource::<RenderDevice>().limits()
            ),
            Some(Storage::Dense)
        );
        if matches!(step, Some(10 | 11)) {
            assert_eq!(layout.regions[0].screen.size(), layout.size);
        }
        let _reference = world
            .resource::<SharedBudget>()
            .admit(&layout, &Storage::Dense, Work::Readback(Scan::Full), None)
            .expect("dense comparison budget");
        let scratch = Scratch::new(world, &layout, None, None);
        let frame = Frame {
            world,
            layout: &layout,
            scratch: &scratch,
            fades,
            audit: None,
        };
        assert_eq!(self.gather(&frame), None);
        let (dense, overlay) = self.inspect(world, &layout, &scratch, Scan::Full, step == Some(4));
        assert_eq!(used == 0, step == Some(11));
        assert_eq!(used, dense.occupied(pool.side));
        assert_eq!(
            actual.owners,
            dense.digest(&layout),
            "decoded winner mismatch at {step:?}"
        );
        assert_eq!(actual.overlay, overlay, "overlay mismatch at {step:?}");
        eprintln!(
            "parity,{step:?},winners={},overlay={}",
            actual.owners, overlay
        );
        if layout.size == uhd::SIZE_4K {
            eprintln!(
                "motion_4k,draws={},used={used},dense_bytes={},retry={retry}",
                layout.regions.len(),
                layout.bytes
            );
        }
        if !retry && layout.size == UVec2::new(1920, 1080) {
            controls::report_motion(layout.size, dense.masks(), pool.side, used, step);
        }
        if let Some(step) = step {
            eprintln!("motion,{step},{},{used},{retry}", fades.len());
        }
        if step == Some(0) {
            assert!(dense.transparent, "expected a transparent front winner");
        } else if step == Some(4) {
            assert!(dense.tie, "expected an occupied depth tie");
        }
        actual.overlay
    }
}

struct Collected {
    layout: Layout,
    scratch: Scratch,
    grant: shared::Grant,
    used: u32,
    retry: bool,
    prepare: std::time::Duration,
}

// Cross at exactly the same pose and depth on step four. On the return
// trip the new occupant of the vacant slot runs out of phase.
fn animate(app: &mut App, actor: Entity, step: u8, direction: f32) {
    let t = f32::from(step % 12);
    let offset = (t - 4.) * direction;
    let alpha = (t / 6.).min(1.);
    let world = app.world_mut();
    world.get_mut::<Transform>(actor).unwrap().translation = Vec3::new(2. * offset, 0., offset);
    world.get_mut::<AnimationPlayer>(actor).unwrap().playing = true;
    let draw = world.get::<Children>(actor).unwrap()[0];
    world
        .get_mut::<crate::SkinnedUniforms>(draw)
        .unwrap()
        .outline_offset = 0.1 + 0.4 * alpha;
    world
        .entity_mut(actor)
        .insert(Effect(SurfaceFade::Uniform(if direction > 0. {
            alpha
        } else {
            1. - alpha
        })));
}

#[test]
#[ignore = "requires supervision, High, vanilla assets and a linear camera"]
fn moving_overlap() {
    let label = supervised_case();
    let (mut app, ..) = opening(&label);
    driver::summary(&mut app, &label).unwrap();
}

struct Zoom {
    camera: Entity,
    // Sample the same animation times even after a long hold.
    times: [f32; 4],
}

impl Zoom {
    fn position(&self, app: &mut App, step: u8) {
        let z = match step {
            0..=2 => 155.,
            8 => 65.,
            9 => 30.,
            10 => 14.,
            11 => 3.,
            _ => 100.,
        };
        let x = if step == 10 { 12. } else { 0. };
        app.world_mut()
            .get_mut::<Transform>(self.camera)
            .unwrap()
            .translation = Vec3::new(x, 28., z);
    }
}

fn opening(label: &str) -> (App, [Entity; 2], Pipelines, ViewPool, Zoom) {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    let (Subject::Overlap, size, tile) = parity_case(label).unwrap() else {
        panic!("use overlap");
    };
    let mut app = setup(Path::Trial, false);
    let camera = camera(&mut app, Transform::from_xyz(0., 28., 100.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    let model = parse_voxel_model(&owners::vanilla("soldier_cowboy_pink.xml")).unwrap();
    let clips = parse_animation_asset(&owners::vanilla("soldier_animations.xml")).unwrap();
    let model = app.world_mut().resource_mut::<Assets<_>>().add(model);
    let clips = app.world_mut().resource_mut::<Assets<_>>().add(clips);
    let spawn = |app: &mut App| owners::spawn(app, model.clone(), clips.clone(), "running", 8.);
    let mut second = Some(spawn(&mut app));
    let first = spawn(&mut app);
    ready(&mut app, Path::Trial, camera, 2);
    let mut pool = ViewPool::new(&app, tile);
    pool.resize(&mut app, camera, size);
    supervision::admit(&mut app, label).unwrap();
    let old = reuse::binding(&app, second.unwrap());
    let steady = reuse::binding(&app, first);
    let pipelines = Pipelines::new(&app, size, tile);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    let start = driver::completed(&app);
    let mut zoom = Zoom {
        camera,
        times: [0.; 4],
    };
    for step in 0..20_u8 {
        zoom.position(&mut app, step);
        let previous = app.world().get::<AnimationPlayer>(first).unwrap().time;
        if (8..=11).contains(&step) {
            zoom.times[usize::from(step - 8)] = previous;
        }
        animate(&mut app, first, step, 1.);
        if step == 8 {
            app.world_mut().despawn(second.take().unwrap());
        } else if step == 12 {
            let actor = spawn(&mut app);
            app.world_mut()
                .entity_mut(actor)
                .insert(Effect(SurfaceFade::Uniform(1.)));
            second = Some(actor);
        } else if let Some(actor) = second {
            animate(&mut app, actor, step, -1.);
        }
        app.update();
        let now = app.world().get::<AnimationPlayer>(first).unwrap().time;
        assert_ne!(previous.to_bits(), now.to_bits());
        let survivor = reuse::binding(&app, first);
        assert_eq!(steady.slot, survivor.slot);
        let route = app.sub_app(RenderApp).world().resource::<Route>();
        assert_eq!(route.draws.len(), 1 + usize::from(second.is_some()));
        if let Some(actor) = second {
            let other = reuse::binding(&app, actor);
            assert_eq!(other.points, survivor.points);
            assert_eq!(old.slot, other.slot);
            if step >= 12 {
                assert_ne!(old.draw, other.draw);
            } else {
                assert_eq!(
                    now.to_bits(),
                    app.world()
                        .get::<AnimationPlayer>(actor)
                        .unwrap()
                        .time
                        .to_bits()
                );
            }
        }
        pipelines.check(&app, &mut pool, step);
        assert_eq!(driver::completed(&app), start + u32::from(step) + 1);
    }
    assert!(pool.retries > 1);
    (app, [first, second.unwrap()], pipelines, pool, zoom)
}
