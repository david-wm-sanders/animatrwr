//! Stage 6A. Inventory the standalone Classic control outside timed runs.
//! Count buffer payloads, not allocator pages, driver memory or CPU vectors.
use super::*;
use crate::render::skinning::SkinningScratch;
use bevy::render::RenderApp;

#[derive(Default)]
struct Budget {
    // Previously gathered characters retain independent hits until resolve.
    hits: u64,
    render_peak: u64,
    verify_peak: u64,
}

fn list_bytes(gpu: &RenderResources, lists: &Lists) -> (u64, u64, u64) {
    // Scan offsets are exclusive. Only the ID array has a spare tail.
    let headers = words(gpu, &lists.headers);
    let &[offset, count] = headers.last_chunk::<2>().unwrap();
    let used = u64::from(offset + count) * 4;
    let reserved = lists.ids.size();
    assert!(used <= reserved);
    let metadata = lists.headers.size() + lists.sums.size() + lists.cursors.size();
    (metadata, used, reserved)
}

impl Budget {
    fn phase(&mut self, payload: u64, staging: u64) {
        self.render_peak = self.render_peak.max(self.hits + payload);
        self.verify_peak = self.verify_peak.max(self.hits + payload + staging);
    }

    fn gather(
        &mut self,
        gpu: &RenderResources,
        frame: &Frame,
        fine: &Lists,
        coarse: Option<&Lists>,
        hits: &Buffer,
    ) {
        let [batch] = frame.batches.as_slice() else {
            panic!("expected one isolated cloud")
        };
        let points = batch.points.size();
        let poses = batch.poses.size();
        let centres = frame.centres.as_ref().map_or(0, |buffer| buffer.size());
        let params = batch.params.size() * batch.passes.len() as u64;
        let keys = frame.winners.size();
        let colors = frame.colors.size();
        let records = fine.records.size();
        let hit_bytes = hits.size();
        let base = points + poses + centres + params + keys + colors;
        // Allow the skinning job to remain queued up to the first blocking
        // status read. Header and hit readbacks run after that submission.
        let job = u64::from(frame.skin_jobs) * size_of::<[u32; 4]>() as u64;
        let (meta, used, capacity) = list_bytes(gpu, fine);
        let fine_bytes = meta + capacity + records + fine.status.size();
        let (extra, region_used, region_capacity) = coarse.map_or((0, 0, 0), |bins| {
            assert_eq!(bins.records.id(), fine.records.id());
            assert_eq!(bins.status.id(), fine.status.id());
            list_bytes(gpu, bins)
        });
        // Region storage is released after inspection. Readbacks are serial.
        let gather = base + fine_bytes + hit_bytes;
        let with_regions = gather + extra + region_capacity;
        self.phase(with_regions + job, fine.status.size());
        self.phase(with_regions, fine.headers.size());
        self.phase(gather, hit_bytes.max(keys).max(colors));
        self.hits += hit_bytes;
        let n = batch.count;
        eprintln!(
            "gather,{n},{points},{poses},{centres},{params},{keys},{colors},{records},{meta},{used},{capacity},{extra},{region_used},{region_capacity},{hit_bytes}"
        );
    }

    fn resolve(&mut self, name: &str, size: UVec2) {
        let image = u64::from(size.element_product()) * size_of::<Vec4>() as u64;
        self.phase(image + size_of::<[Effect; 2]>() as u64, image);
        eprintln!(
            "peak,{name},{},{},{},{}",
            self.hits, image, self.render_peak, self.verify_peak
        );
    }
}

fn scene(
    trial: &mut Trial,
    name: &str,
    cam: &Camera,
    path: Pathway,
    actors: &[(&VoxelModelAsset, Instance)],
    effects: [Effect; 2],
) -> Vec<Vec4> {
    let mut budget = Budget::default();
    let mut clouds = Vec::new();
    assert!((1..=2).contains(&actors.len()));
    for ((model, draw), effect) in actors.iter().zip(effects) {
        let frame = cam.frame(&mut trial.renderer, &model.points, draw, true);
        let needs_pose = effect[2] > 0. || effect[3] > 0.;
        let collection = if needs_pose {
            Collection::Posed
        } else {
            Collection::Bind
        };
        let cloud = trial.inspect_surface(&frame, path, collection, |fine, coarse, hits| {
            budget.gather(&trial.renderer.gpu, &frame, fine, coarse, hits);
        });
        if trial.renderer.skin.is_none() {
            verify_fused(trial, &frame, &cloud, needs_pose);
        }
        clouds.push(cloud);
    }
    budget.resolve(name, cam.size);
    trial.resolve(&clouds[0], clouds.last().unwrap(), effects)
}

// Compare direct split and (where supported) packed selection against the
// tiled result. Reuse targets only after collecting the independent hits.
fn verify_fused(trial: &Trial, frame: &Frame, cloud: &Surface, needs_pose: bool) {
    let centre_bytes = frame.centres.as_ref().map_or(0, |buffer| buffer.size());
    assert!(frame.centres.is_none());
    assert_eq!(frame.skin_jobs, 0);
    let renderer = &trial.renderer;
    let points = frame.batches[0].count;
    let occupied = cloud.pixels.iter().filter(|p| p.owner != 0).count();
    assert!(occupied > 0);
    let direct = renderer.verified(frame);
    for (i, ((a, b), hit)) in direct
        .iter()
        .zip(&cloud.pixels)
        .zip(&cloud.hits)
        .enumerate()
    {
        assert_eq!(a, b, "direct and tiled winners at sample {i}");
        assert_eq!(hit.rgba, b.color, "winner colour at sample {i}");
    }
    // Logical evaluations, excluding padding lanes and empty samples.
    let repeated = if needs_pose { occupied } else { 0 };
    let packed = renderer.packed.as_ref().map(|_| points);
    eprintln!(
        "fused,centre_bytes={centre_bytes},skin_jobs={},tiled={points},split={}+{points},packed={packed:?},winner_transforms={repeated}",
        frame.skin_jobs, points
    );
}

// Exercise the live allocator separately. No standalone frame or readback
// should contribute to these numbers. The grid count is a capacity input.
fn retention(app: &mut App) {
    let world = app.sub_app_mut(RenderApp).world_mut();
    let mut scratch = SkinningScratch::from_world(world);
    let device = world.resource::<RenderDevice>();
    let mut previous = None;
    let mut capacity = 0;
    for (required, reserved) in [
        (0, 0),
        (1923, 1923),
        (1923, 1923),
        (2009, 2884),
        (562_442, 562_442),
        (1923, 562_442),
        (0, 562_442),
    ] {
        scratch.update(device, std::iter::once((0, required)));
        let bytes = scratch.buffer.as_ref().map_or(0, |b| b.size());
        let id = scratch.buffer.as_ref().map(Buffer::id);
        let live: usize = scratch.ranges.iter().map(ExactSizeIterator::len).sum();
        assert_eq!(live, required);
        eprintln!("scratch,{required},{bytes},{}", id != previous);
        assert_eq!(bytes, reserved * 16);
        assert_eq!(id != previous, required > capacity);
        capacity = usize::try_from(reserved).unwrap();
        previous = id;
    }
}

#[test]
#[ignore = "supervised, installed vanilla assets, no timing"]
fn profile_staged_budget() {
    profile_budget(Audit::Staged);
}

#[test]
#[ignore = "supervised, installed vanilla assets, no timing"]
fn profile_fused_budget() {
    profile_budget(Audit::Fused);
}

#[test]
#[ignore = "supervised, installed vanilla assets, no timing"]
fn profile_projected_effects() {
    profile_budget(Audit::Projection);
}

#[test]
#[ignore = "supervised staged and fused parity with installed vanilla assets"]
fn profile_surface_parity() {
    profile_budget(Audit::Parity);
}

enum Audit {
    Parity,
    Staged,
    Fused,
    Projection,
}

fn profile_budget(audit: Audit) {
    let fused = !matches!(audit, Audit::Staged);
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let models =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let xml = |name| std::fs::read_to_string(models.join(format!("{name}.xml"))).unwrap();
    let [agent, panda, cowboy] = [
        "soldier_agent_female",
        "costume_panda",
        "soldier_cowboy_pink",
    ]
    .map(|name| parse_voxel_model(&xml(name)).unwrap());
    let anim = parse_animation_asset(&xml("soldier_animations")).unwrap();
    let clip = &anim.clips[anim.name_to_index["running"]];
    let renderer = Rasteriser::build(
        Coverage::Billboards {
            samples: SAMPLES,
            right: Vec3::X,
            up: Vec3::Y,
        },
        fused,
    );
    let mut app = supervised(&renderer.gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let mut trial = Trial::new(renderer);
    let label = match audit {
        Audit::Parity => "surface-parity",
        Audit::Staged => "staged-budget",
        Audit::Fused => "fused-budget",
        Audit::Projection => "projected-effects",
    };
    supervision::admit_timing(&mut app, label).unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    if matches!(audit, Audit::Projection | Audit::Parity) {
        let review = if matches!(audit, Audit::Parity) {
            parity::review
        } else {
            projection::review
        };
        review(&mut app, &mut trial, [&agent, &panda, &cowboy], clip);
        supervision::boundary(&mut app, "after").unwrap();
        return;
    }
    // The staged retention test itself allocates a centre buffer.
    if !fused {
        retention(&mut app);
    }
    app.update();
    let cam = Camera::new(UVec2::splat(320), TARGET, Vec3::new(14., 9., 88.));
    let actors = [(
        &cowboy,
        pose(
            &cowboy,
            clip,
            (2.5 * clip.speed).rem_euclid(clip.end_time),
            Vec3::ZERO,
        ),
    )];
    let small = |trial: &mut Trial| {
        scene(
            trial,
            "motion-75",
            &cam,
            Pathway::Flat,
            &actors,
            [motion::sweep(2.5), OFF],
        )
    };
    let first = small(&mut trial);
    write(&mut output("motion-75"), &first);
    app.update();
    assert!(first.iter().eq(&small(&mut trial)));
    if std::env::var_os("RWR_RASTER_PILOT").is_none() {
        stills(&agent, &panda, clip, |name, cam, actors, path| {
            app.update();
            let second = if actors.len() > 1 { SOLID } else { OFF };
            let image = scene(&mut trial, name, cam, path, actors, [SOLID, second]);
            write(&mut output(&format!("{name}-classic-compute")), &image);
        });
        app.update();
        assert!(first.iter().eq(&small(&mut trial)));
    }
    supervision::boundary(&mut app, "after").unwrap();
}
