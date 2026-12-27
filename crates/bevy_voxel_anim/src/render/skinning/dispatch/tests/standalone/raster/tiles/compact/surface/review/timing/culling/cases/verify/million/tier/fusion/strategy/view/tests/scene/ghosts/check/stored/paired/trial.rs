use super::*;
pub(super) const STEPS: u32 = 12;
const FRAMES: usize = 24;

fn prepare(
    world: &World,
    id: Entity,
    case: FixtureCase,
    size: UVec2,
    positions: &[Vec3],
    grant: budget::Grant,
) -> (Pair, URect) {
    let account = world.resource::<budget::Account>();
    let host = world.resource::<Host>();
    let pipes = &host.pipes;
    let gpu = &pipes.renderer.gpu;
    let view = world.get::<ExtractedView>(id).unwrap();
    let mut arms = (!matches!(case, FixtureCase::Cowboy | FixtureCase::Glass))
        .then(|| verify::arm_models(false));
    let mut bytes = 0;
    let tiers: Vec<_> = positions
        .iter()
        .map(|&position| {
            let (model, clip) = if let Some((models, clip)) = &mut arms {
                (models.next().unwrap(), clip.clone())
            } else {
                (host.model.clone(), host.clip.clone())
            };
            let tier =
                State::model_tier(key_for_size(size), review_for_size(view, size), model, clip);
            let n = count(tier.case.fixture.points.len());
            bytes += Bins::sizes(size, n, &gpu.0.limits())
                .unwrap()
                .iter()
                .sum::<u64>()
                + u64::from(n) * 24
                + (1 << 20);
            (tier, position)
        })
        .collect();
    let other = account.shared.auxiliary(bytes + (1 << 20)).unwrap();
    let dense = Dense::new(gpu, size);
    let kernels = Bins::new(gpu);
    let mut dir = Directory::new(size);
    let mut actors: Vec<_> = tiers
        .into_iter()
        .map(|(tier, pos)| Actor::new(pipes, &kernels, &dense, tier, pos))
        .collect();
    for (rank, actor) in actors.iter_mut().enumerate().rev() {
        dir.add(count(rank), actor.bounds());
    }
    let base = account.shared.current().1;
    let pages = dir.upload(gpu, account, &grant).unwrap();
    let stored = account.shared.current().1 - base;
    let bounds = pages.bounds().unwrap_or_default();
    let rows: Vec<_> = actors
        .iter()
        .map(|a| (a.bins.data.each_ref(), true))
        .collect();
    let demand = Demand::pack(world, size, pages.directory(), &rows, false);
    let replay = account.shared.current().1 - base - stored;
    let flags = writable(gpu, 4 * (FRAMES * actors.len()).max(1) as u64);
    eprintln!(
        "matched_bytes,{bytes},{base},{stored},{replay},{},{}",
        demand.inputs.size(),
        account.shared.current().1
    );
    let direct = packing().then(|| direct::Target::new(world, &actors));
    let pair = Pair {
        direct,
        redirected: false,
        actors,
        dense,
        pages,
        demand,
        _grant: grant,
        _other: other,
        mode: Mode::Fixed,
        step: 0,
        frames: 0,
        producer: vec![],
        flags,
        timed: false,
        calls: 0,
    };
    (pair, bounds)
}

fn rectangles() -> bool {
    std::env::var_os("RWR_F4_OCCUPANCY").is_some()
}

fn packing() -> bool {
    std::env::var_os("RWR_F4_DIRECT").is_some()
}

fn select(app: &mut App, id: Entity, bounds: URect, path: char, cache: bool) {
    let store = !packing() && path != 'B';
    let world = app.sub_app_mut(RenderApp).world_mut();
    {
        let mut guard = world.get::<Matched>(id).unwrap().0.lock().unwrap();
        let Pair {
            actors,
            direct,
            redirected,
            ..
        } = &mut *guard;
        if *redirected != (path == 'D') {
            direct.as_mut().unwrap().swap(actors);
            *redirected = path == 'D';
        }
    }
    let device = world.resource::<RenderDevice>();
    let view = if store {
        ProviderView::new::<Consumer<true, false>>(device)
    } else if cache {
        ProviderView::new::<Consumer<false, true>>(device)
    } else {
        ProviderView::new::<Consumer<false, false>>(device)
    };
    let mut view = view.unwrap().with_bounds(bounds);
    if rectangles() {
        lists::setup_matched(&world.resource::<Host>().pipes.renderer, &mut view);
    }
    world.entity_mut(id).insert(view);
}

fn verify_steps(
    app: &mut App,
    cam: Entity,
    id: Entity,
    bounds: URect,
    cached: bool,
    label: &str,
    size: UVec2,
) {
    use bevy_msaa_oit::experimental::CpuProfile;
    if rectangles() {
        app.sub_app_mut(RenderApp).init_resource::<CpuProfile>();
    }
    let mut reference = None;
    for path in if packing() { ['B', 'D'] } else { ['A', 'B'] } {
        select(app, id, bounds, path, cached);
        app.update();
        update_until(app, |a| {
            a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
        });
        let mut hashes = vec![];
        for step in 0..STEPS {
            app.sub_app(RenderApp)
                .world()
                .get::<Matched>(id)
                .unwrap()
                .0
                .lock()
                .unwrap()
                .step = step;
            app.update();
            let image = screenshot(app, cam);
            assert_eq!(image.len(), size.element_product() as usize * 4);
            assert_eq!(
                app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
                Some(Ok(()))
            );
            hashes.push(blake3::hash(&image));
        }
        let world = app.sub_app(RenderApp).world();
        let pair = world.get::<Matched>(id).unwrap().0.lock().unwrap();
        for actor in &pair.actors {
            assert_eq!(
                words::<u32>(
                    &world.resource::<Host>().pipes.renderer.gpu,
                    &actor.bins.status
                ),
                [0]
            );
        }
        let trial = world.get::<TileBatching>(id).unwrap();
        let schedule = if rectangles() {
            let cpu = world.resource::<CpuProfile>();
            let draws = cpu.queued_draws() as usize;
            let bins = cpu.last_bins().unwrap();
            assert_eq!(draws, 8);
            ((bins.scheduled, draws), (bins.mesh, draws, draws))
        } else {
            (trial.counts(), trial.capture_counts())
        };
        assert!(schedule.0.0 > 0 && schedule.1.2 > 0);
        eprintln!(
            "matched_scene,{label},{path},{cached},{schedule:?},{}",
            hashes
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        );
        assert_eq!(
            *reference.get_or_insert_with(|| (schedule, hashes.clone())),
            (schedule, hashes)
        );
    }
    if rectangles() {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .remove_resource::<CpuProfile>()
            .unwrap();
    }
}

fn exercise(
    app: &mut App,
    case: FixtureCase,
    label: &str,
    size: UVec2,
    positions: &[Vec3],
    z: f32,
) {
    let world = app.sub_app(RenderApp).world();
    let shared = world.resource::<budget::Account>().shared.clone();
    let before = shared.current();
    if rectangles() {
        assert_eq!(size, EXTENT);
        assert_eq!(std::env::var("RWR_RESOLVE_TILES").unwrap(), "32");
    }
    let limits = world.resource::<RenderDevice>().limits();
    let dense = u64::from(size.element_product()) * 64;
    assert!(
        dense / 2
            <= limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
    );
    let grant = budget::Grant::new(&shared, &limits, size, [(dense, dense)]).unwrap();
    let geometry = shared.auxiliary(35 * 2 * 80).unwrap();
    let cam = camera_at_size(app, size);
    app.world_mut().entity_mut(cam).insert((
        eye(z),
        MsaaOit {
            fragment_pool_bytes: budget::POOL,
        },
    ));
    app.update();
    let id = render_id(app, cam);
    let world = app.sub_app_mut(RenderApp).world_mut();
    let (pair, bounds) = prepare(world, id, case, size, positions, grant);
    world.entity_mut(id).insert((
        Matched(Mutex::new(pair)),
        TileBatching::default(),
        Consumer::<true, false>,
        Consumer::<false, true>,
        Consumer::<false, false>,
    ));
    let glass = case.glass(app, cam, z);
    let cached = matches!(case, FixtureCase::Cowboy | FixtureCase::Edge);
    verify_steps(app, cam, id, bounds, cached, label, size);
    let batches = app
        .sub_app(RenderApp)
        .world()
        .get::<TileBatching>(id)
        .unwrap()
        .counts()
        .1;
    let samples = (2048 / (4 + 3 * positions.len().max(1) + batches * 2)).clamp(1, 12);
    let pilot = std::env::var_os("RWR_F4_PILOT").is_some();
    let orders = if packing() {
        ["01BD", "DB10", "BD01", "10DB", "BD"]
    } else {
        ["01AB", "BA10", "AB01", "10BA", "AB"]
    };
    for mode in [Mode::Frozen, Mode::Fixed, Mode::Motion] {
        if packing() && mode == Mode::Frozen {
            continue;
        }
        for (round, order) in orders.iter().enumerate() {
            let profile = round == 4;
            if pilot && !profile && round > 0 {
                continue;
            }
            for path in order.chars() {
                select(app, id, bounds, path, cached);
                timing::window(
                    app,
                    id,
                    &format!("{label},{mode:?},{round},{path}"),
                    mode,
                    profile,
                    if profile {
                        samples
                    } else if pilot {
                        12
                    } else {
                        FRAMES
                    },
                );
            }
        }
    }
    for e in glass {
        app.world_mut().despawn(e);
    }
    app.world_mut().despawn(cam);
    app.update();
    drop(geometry);
    assert_eq!(shared.current(), before);
}

#[test]
#[ignore = "Supervised matched consumer windows"]
fn verify_bevy_matched() {
    configured_case(
        |app| {
            app.add_plugins(MsaaOitPlugin);
            app.sub_app_mut(RenderApp)
                .init_resource::<budget::Account>();
        },
        |app| {
            let size = producer::requested_size().unwrap_or(EXTENT);
            for label in std::env::var("RWR_F4").unwrap().split(',') {
                let case = match label {
                    "edge" => FixtureCase::Edge,
                    "deep" => FixtureCase::Deep(9),
                    "pair" => FixtureCase::Deep(2),
                    "glass" => FixtureCase::Glass,
                    "cowboy" | "near" | "far" | "full" | "partial" | "apart" => FixtureCase::Cowboy,
                    _ => panic!("unknown fixture {label}"),
                };
                let (mut positions, mut z) = case.positions(app);
                match label {
                    "near" => z = 65.,
                    "far" => z = 180.,
                    "full" | "partial" | "apart" => {
                        let centre = positions[0];
                        let cols: u16 = if label == "apart" { 2 } else { 4 };
                        let rows: u16 = if label == "apart" { 1 } else { 3 };
                        z = if label == "apart" { 140. } else { 280. };
                        positions = (0..rows)
                            .flat_map(|r| {
                                (0..cols).map(move |c| {
                                    let x = (f32::from(c) - f32::from(cols - 1) * 0.5) * 66.;
                                    let y = (f32::from(r) - f32::from(rows - 1) * 0.5) * 68.;
                                    centre
                                        + Vec3::new(
                                            x + if label == "partial" { 18. } else { 0. },
                                            y,
                                            0.,
                                        )
                                })
                            })
                            .collect();
                    }
                    _ => {}
                }
                exercise(app, case, label, size, &positions, z);
            }
        },
    );
}
