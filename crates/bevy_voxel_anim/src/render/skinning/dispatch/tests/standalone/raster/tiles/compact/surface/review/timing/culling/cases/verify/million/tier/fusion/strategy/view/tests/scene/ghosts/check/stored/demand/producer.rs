//! 9.4F.4. Project directly into replay inputs. No Stored component,
//! surface allocation, dense depth snapshot or oracle is needed to run B.
use super::*;
use crate::render::surface::tests::admission::SharedBudget;
use measure::{Case, Timed};
use scale::atlas::producer::Bins;

struct ProjectionInputs {
    buffers: [Buffer; 5],
    bounds: URect,
    _scratch: Lease,
}

fn project(world: &World, tier: &Tier, position: Vec3, kernels: &Bins) -> ProjectionInputs {
    let pipes = &world.resource::<Host>().pipes;
    let r = &pipes.renderer;
    let gpu = &r.gpu;
    let fixture = &tier.case.fixture;
    let limits = gpu.0.limits();
    let points = count(fixture.points.len());
    let bytes = Bins::sizes(tier.size, points, &limits)
        .unwrap()
        .iter()
        .sum::<u64>();
    // Charge source points, posed centres and all bins before allocating.
    // As in Stage 8, reserve 1 MiB for the single pose, jobs, uniforms,
    // directory, range rows, status readback and upload padding.
    let shared = &world.resource::<budget::Account>().shared;
    let scratch_lease = shared
        .auxiliary(bytes + u64::from(points) * 24 + (1 << 20))
        .unwrap();
    let pose = fixture
        .sample_poses(
            &mut crate::PoseSampler::default(),
            &tier.case.model,
            &tier.case.clip,
            0.,
        )
        .next()
        .unwrap();
    let mut draws = tier.draws(&[pose]);
    assert_eq!(draws.len(), 1);
    draws[0].world = Mat4::from_translation(position);
    let mut cpu = Cpu::default();
    let scenes = tier.scenes(0, &draws, true, &mut cpu);
    let scene = &scenes[0];
    let bounds = padded_bounds(scene);
    let scratch = Scratch::with_layers(r, &fixture.points, &draws, 1, 1);
    let bones = r.storage(bytemuck::cast_slice(&pose));
    let trial = tier.trials[0];
    let mut batch = Batch::new(
        pipes,
        &scratch,
        &bones,
        &draws,
        trial.batch,
        tier.job_capacity(),
        None,
    );
    batch.chunks.select(&fixture.jobs, trial.chunk);
    let replay = batch.prepare(pipes, &scratch, scene, &fixture.jobs, &mut cpu);
    let mut encoder = gpu.0.create_command_encoder(&default());
    replay.run(&mut encoder, &mut |_| {});
    let records = &scratch.records[0];
    let status = writable(gpu, 4);
    let [headers, sums, ids] = kernels.encode(gpu, &mut encoder, tier.size, records, &status);
    gpu.1.submit([encoder.finish()]);
    // Untimed evidence only. Never feed a failed scatter into the resolver.
    assert_eq!(words::<u32>(gpu, &status), [0], "incomplete replay bins");
    let paint = tier.actor_paint(&scene.views[0].camera, &draws[0], 0, 0);
    let style = writable(gpu, 20);
    gpu.1.write_buffer(&style, 0, bytemuck::cast_slice(&paint));
    ProjectionInputs {
        buffers: [records.clone(), headers, sums, ids, style],
        bounds,
        _scratch: scratch_lease,
    }
}

fn produce(
    world: &World,
    id: Entity,
    case: Case,
    positions: &[Vec3],
    size: UVec2,
) -> (Demand, URect) {
    let host = world.resource::<Host>();
    let view = world.get::<ExtractedView>(id).unwrap();
    assert_eq!(view.viewport.zw(), size);
    let kernels = Bins::new(&host.pipes.renderer.gpu);
    let key = key_for_size(size);
    let mut arms = (!matches!(case, Case::Cowboy | Case::Glass)).then(|| verify::arm_models(false));
    let mut dir = Directory::new(size);
    let mut projections = Vec::new();
    let mut bounds: Option<URect> = None;
    for &position in positions {
        let (model, clip) = if let Some((models, clip)) = &mut arms {
            (models.next().unwrap(), clip.clone())
        } else {
            (host.model.clone(), host.clip.clone())
        };
        let tier = State::model_tier(key, review_for_size(view, size), model, clip);
        let inputs = project(world, &tier, position, &kernels);
        bounds = Some(bounds.map_or(inputs.bounds, |r| r.union(inputs.bounds)));
        projections.push(inputs);
    }
    // Match the stored fixture's reversed directory traversal, keeping ranks stable.
    for (rank, p) in projections.iter().enumerate().rev() {
        dir.add(count(rank), p.bounds);
    }
    let rows: Vec<_> = projections
        .iter()
        .map(|p| (p.buffers.each_ref(), true))
        .collect();
    let inputs = Demand::pack(world, size, dir, &rows, false);
    let rect = bounds.map_or_else(URect::default, |rect| {
        URect::from_corners(rect.min / 8 * 8, rect.max.map(|n| n.div_ceil(8) * 8))
    });
    (inputs, rect)
}

fn inspect(app: &mut App, case: Case, size: UVec2) {
    let (positions, z) = case.positions(app);
    let world = app.sub_app(RenderApp).world();
    let shared = world.resource::<budget::Account>().shared.clone();
    let before = shared.current();
    let grant = budget::Grant::new(
        &shared,
        &world.resource::<RenderDevice>().limits(),
        size,
        [],
    )
    .unwrap();
    let geometry = shared.auxiliary(31 * 2 * 80).unwrap();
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
    let (inputs, bounds) = produce(world, id, case, &positions, size);
    let directory = inputs.offsets.size() + inputs.regions.size();
    assert_eq!(shared.current().0, directory);
    assert!(inputs.trace.is_none());
    let bytes = inputs.inputs.size();
    world.entity_mut(id).insert((
        inputs,
        Timed::<false>,
        Timed::<true>,
        TileBatching::default(),
    ));
    let glass = case.glass(app, cam, z);
    let mut reference = None;
    for cached in [false, true] {
        measure::select(app, id, bounds, cached);
        app.update();
        update_until(app, |a| {
            a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
        });
        let image = screenshot(app, cam);
        assert_eq!(image.len(), size.element_product() as usize * 4);
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
            Some(Ok(()))
        );
        let world = app.sub_app(RenderApp).world();
        assert!(world.get::<Stored>(id).is_none());
        let batching = world.get::<TileBatching>(id).unwrap();
        let schedule = (batching.counts(), batching.capture_counts());
        assert!(schedule.0.0 > 0 && schedule.1.2 > 0);
        let digest = blake3::hash(&image);
        assert_eq!(
            *reference.get_or_insert((schedule, digest)),
            (schedule, digest)
        );
        eprintln!(
            "independent,{case:?},{},{},{cached},{directory},{bytes},{},{},{schedule:?},{digest}",
            size.x,
            size.y,
            shared.current().1,
            shared.trial_peak().1
        );
    }
    for entity in glass {
        app.world_mut().despawn(entity);
    }
    app.world_mut().despawn(cam);
    app.update();
    drop(grant);
    drop(geometry);
    assert_eq!(shared.current(), before);
}

#[test]
#[ignore = "Supervised independent on-demand producer"]
fn verify_bevy_independent() {
    configured_case(
        |app| {
            app.add_plugins(MsaaOitPlugin);
            // Limit winner storage to 1 MiB. Even a single pair of 256 x 256
            // dense pages would cost 4 MiB. Only directory leases should fit.
            app.sub_app_mut(RenderApp)
                .insert_resource(SharedBudget::new(1 << 20, 3072 << 20))
                .init_resource::<budget::Account>();
        },
        |app| match requested_size() {
            None => {
                for case in [
                    Case::Cowboy,
                    Case::Edge,
                    Case::Glass,
                    Case::Deep(2),
                    Case::Deep(5),
                    Case::Deep(9),
                ] {
                    inspect(app, case, EXTENT);
                }
            }
            Some(size) => inspect(app, Case::Cowboy, size),
        },
    );
}

pub(super) fn requested_size() -> Option<UVec2> {
    match std::env::var("RWR_DEMAND_HEIGHT").as_deref() {
        Err(std::env::VarError::NotPresent) => None,
        Ok("1080") => Some(UVec2::new(1920, 1080)),
        Ok("1440") => Some(UVec2::new(2560, 1440)),
        Ok("2160") => Some(UVec2::new(3840, 2160)),
        _ => panic!("unsupported demand height"),
    }
}

// Independent process so B never inherits the stored route's high water.
#[test]
#[ignore = "Supervised stored reference for the resolution sweep"]
fn verify_bevy_stored_scale() {
    configured_case(setup_stored, |app| {
        let size = requested_size().unwrap_or(EXTENT);
        let (positions, z) = Case::Cowboy.positions(app);
        let world = app.sub_app(RenderApp).world();
        let host = world.resource::<Host>();
        let model = host.model.clone();
        let clip = host.clip.clone();
        let shared = world.resource::<budget::Account>().shared.clone();
        let before = shared.current();
        let cam = verify::sized_models(app, std::iter::once(model), &clip, size);
        cases::position(app, cam, &positions, z);
        let glass = Case::Cowboy.glass(app, cam, z);
        update_until(app, |a| {
            a.world().resource::<MsaaOitDiagnostics>().rendered(cam) == Some(Ok(()))
        });
        let image = screenshot(app, cam);
        assert_eq!(
            app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
            Some(Ok(()))
        );
        let id = render_id(app, cam);
        let world = app.sub_app(RenderApp).world();
        let stored = world.get::<Stored>(id).unwrap();
        assert!(stored.mixed.load(Ordering::Relaxed));
        stored.clouds[0]
            .runner
            .stream
            .live
            .validate(&world.resource::<Host>().pipes.renderer.gpu);
        let batching = world.get::<TileBatching>(id).unwrap();
        let schedule = (batching.counts(), batching.capture_counts());
        eprintln!(
            "stored_scale,{},{},{},{},{},{schedule:?},{}",
            size.x,
            size.y,
            shared.current().0,
            shared.current().1,
            shared.trial_peak().1,
            blake3::hash(&image)
        );
        for entity in glass {
            app.world_mut().despawn(entity);
        }
        app.world_mut().despawn(cam);
        app.update();
        assert_eq!(shared.current(), before);
    });
}
