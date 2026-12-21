//! Check both paths against one extraction, before advancing the simulation.
//! The synchronous readbacks are for parity only. Never time them as playback.
mod retention;
mod returns;
use super::policy::Policy;
use super::*;
use crate::components::AnimationPlayer;

struct Pipelines {
    dense: Compositor,
    tiled: Compositor,
}

impl Pipelines {
    fn for_scratch(&self, scratch: &Scratch) -> &Compositor {
        if scratch.pool.is_some() {
            &self.tiled
        } else {
            &self.dense
        }
    }

    fn gather(&self, frame: &Frame, compact: bool) -> Option<u32> {
        let device = frame.world.resource::<RenderDevice>();
        let mut encoder = device.create_command_encoder(&default());
        let pipeline = self.for_scratch(frame.scratch);
        frame.gather(&mut encoder, pipeline, Gather::Batched, compact, None);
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
        frame.scratch.pool.as_ref().map(|_| {
            demand
                .0
                .get()
                .copied()
                .flatten()
                .expect("missing tile count")
        })
    }

    fn compose(&self, world: &World, scratch: &Scratch) {
        let pipeline = self.for_scratch(scratch);
        let device = world.resource::<RenderDevice>();
        let mut encoder = device.create_command_encoder(&default());
        pipeline.compose(
            world,
            world.resource::<Route>().view,
            &mut encoder,
            scratch,
            true,
            None,
        );
        world.resource::<RenderQueue>().submit([encoder.finish()]);
    }

    fn inspect(&self, world: &World, layout: Layout, scratch: &Scratch) -> Evidence {
        // Read owners before composition overwrites their IDs with sorted links.
        let winners = read(world, &scratch.winners, scratch.winners.size());
        self.compose(world, scratch);
        let output = &self.for_scratch(scratch).trial.output;
        // The overlay read waits for the preceding composition as well.
        Evidence {
            image: Vec::new(), // No screenshot updates between successive poses.
            overlay: read(world, output, output.size()),
            winners,
            slots: scratch
                .pool
                .as_ref()
                .map_or_else(Vec::new, |p| read(world, &p.slots, p.slots.size())),
            layout,
        }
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
    ) -> Collected {
        let mut used = 0;
        let mut prepare = std::time::Duration::ZERO;
        for retry in [false, true] {
            let start = Instant::now();
            let (layout, scratch) = pool.prepare_storage(app, retry).expect("unsupported frame");
            prepare += start.elapsed();
            let demand = self.gather(
                &Frame {
                    world: app.sub_app(RenderApp).world(),
                    layout: &layout,
                    scratch: &scratch,
                    fades,
                    audit: None,
                },
                true,
            );
            if let Some(step) = trace {
                eprintln!(
                    "gather,{step},{retry},{},{}",
                    start.elapsed().as_micros(),
                    layout.bytes
                );
            }
            if let Some(count) = demand {
                assert!(!retry);
                used = count;
                if !pool.accept(&scratch, count, layout.bytes) {
                    continue;
                }
            }
            return Collected {
                layout,
                scratch,
                used,
                retry,
                prepare,
            };
        }
        unreachable!("the second attempt always uses dense storage");
    }

    fn check(&self, app: &App, pool: &mut ViewPool, step: u8) -> Vec<u8> {
        let world = app.sub_app(RenderApp).world();
        let route = world.resource::<Route>();
        let fades = Self::effects(app);
        let Collected {
            layout,
            scratch,
            used,
            retry,
            ..
        } = self.collect(app, pool, &fades, Some(step));
        let actual = self.inspect(world, layout, &scratch);
        drop(scratch);
        let view = world.get::<ExtractedView>(route.view).unwrap();
        let layout = route.layout(app.world(), world, view);
        assert!(layout.bytes <= MAX_WINNER_BYTES);
        if matches!(step, 10 | 11) {
            assert_eq!(layout.regions[0].screen.size(), layout.size);
        }
        let scratch = Scratch::new(world, &layout, None, None);
        let frame = Frame {
            world,
            layout: &layout,
            scratch: &scratch,
            fades: &fades,
            audit: None,
        };
        assert_eq!(self.gather(&frame, false), None);
        let dense = self.inspect(world, layout, &scratch);
        // The camera passes the torso on step 11. The conservative rectangle
        // still spans the viewport, but the previous winners must be gone.
        assert_eq!(used == 0, step == 11);
        assert_eq!(
            u64::from(used),
            audit::tiles(&dense.layout, &dense.winners, pool.side).occupied
        );
        verify_samples(&dense, &actual, pool.side);
        eprintln!("motion,{step},{},{used},{retry}", fades.len());
        actual.overlay
    }
}

struct Collected {
    layout: Layout,
    scratch: Scratch,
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
    resize_view(&mut app, camera, size);
    supervision::admit(&mut app, label).unwrap();
    let old = reuse::binding(&app, second.unwrap());
    let steady = reuse::binding(&app, first);
    let mut pool = ViewPool::new(&app, tile);
    let pipelines = Pipelines {
        dense: Compositor::build(&app, Some(size), OutputLayout::Packed, 1),
        tiled: Compositor::build(&app, Some(size), OutputLayout::Packed, tile),
    };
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
