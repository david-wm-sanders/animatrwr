//! Close the Stage 7 projection tests with independent Classic surfaces.
//! Only the front end changes. Copy each draw's fixed rank range into
//! the existing flat bins so the back end never sees a remapped point ID.
mod million;
mod paged;
mod preflight;
use super::*;

#[test]
fn depth_filter_uses_packed_surface_inputs() {
    let module = validate(EFFECTS, Some("SCENE_DEPTH")).unwrap();
    assert_eq!(kernel_bindings(&module, "pack_surface"), [0, 5, 16, 17]);
}

const PAIR_EFFECTS: [Effect; 2] = [[0.6, 0., 0., 0.], [0.8, 0., 0., 0.]];

struct Verification {
    trial: Trial,
    pack: ComputePipeline,
    unpack: ComputePipeline,
    bone: bones::Kernels,
    cluster: clusters::Kernels,
    depth: depth::DepthPipes,
}

struct SurfaceCheck {
    compact: Buffer,
    headers: Buffer,
    ids: u64,
}

impl Verification {
    fn new(pipes: &Pipelines) -> Self {
        let gpu = &pipes.renderer.gpu;
        Self {
            trial: Trial::new(pipes.renderer.clone()),
            pack: kernel(gpu, EFFECTS, "pack_surface", Some("SCENE_DEPTH")),
            // Only uniform opacity is used. Fetch colour directly from
            // the projected record without repeating a skin transform.
            unpack: kernel(gpu, EFFECTS, "unpack_surface", Some("FUSED")),
            bone: bones::Kernels::new(gpu),
            cluster: clusters::Kernels::new(gpu, 64),
            depth: depth::DepthPipes::new(gpu),
        }
    }

    fn finish<'a>(
        &'a self,
        scene: &Scene,
        points: &[VoxelPoint],
        scratch: &Scratch,
        opaque: &[[u32; 4]],
    ) -> (Replay<'a>, Vec<SurfaceCheck>) {
        let trial = &self.trial;
        let mut renderer = trial.renderer.clone();
        let gpu = &trial.renderer.gpu;
        let camera = &scene.views[0].camera;
        let n = camera.size.element_product() * SAMPLES;
        let depth = renderer.storage(bytemuck::cast_slice(opaque));
        let mut replay = Replay {
            bytes: depth.size(),
            ..default()
        };
        let mut surfaces = Vec::new();
        let mut hits = Vec::new();
        for (slot, draw) in scene.draws.iter().enumerate() {
            let frame = camera.frame(&mut renderer, points, draw, true);
            let fine = trial.flat.prepare(&renderer, &frame, 1 << 18);
            let params = &frame.batches[0].params;
            let compact = storage(gpu, u64::from(n) * 8);
            let hit = storage(gpu, u64::from(n) * 16);
            let pack = bind(
                gpu,
                &self.pack,
                &[
                    (0, params),
                    (5, &frame.winners),
                    (16, &compact),
                    (17, &depth),
                ],
            );
            let unpack = bind(
                gpu,
                &self.unpack,
                &[(0, params), (3, &fine.records), (7, &hit), (16, &compact)],
            );
            let source = scratch.records[0].clone();
            let offset = u64::from(scratch.starts[slot]) * 2 * RECORD;
            assert_eq!(
                fine.records.size(),
                u64::from(count(draw.points.len())) * 2 * RECORD
            );
            replay.bytes += list_bytes(&fine)
                + fine.status.size()
                + fine.records.size()
                + params.size()
                + frame.winners.size()
                + frame.colors.size()
                + compact.size()
                + hit.size();
            surfaces.push(SurfaceCheck {
                compact,
                headers: fine.headers.clone(),
                ids: fine.ids.size(),
            });
            replay.status.push(fine.status.clone());
            replay.labels.extend([BIN, SHADE_VIEW]);
            replay.calls += 6;
            replay.steps.push(Box::new(move |e, stamp| {
                e.copy_buffer_to_buffer(&source, offset, &fine.records, 0, fine.records.size());
                e.clear_buffer(&fine.cursors, 0, None);
                e.clear_buffer(&fine.status, 0, None);
                for i in COUNT..=SCATTER {
                    trial.flat.step(e, &fine, i);
                }
                stamp(e);
                trial.flat.step(e, &fine, SHADE);
                stamp(e);
            }));
            replay.pass(GATHER, &self.pack, pack, n.div_ceil(128));
            replay.pass(GATHER, &self.unpack, unpack, n.div_ceil(128));
            hits.push(hit);
        }
        replay.resolve(trial, &hits, PAIR_EFFECTS, camera.size);
        (replay, surfaces)
    }
}

fn attach<'a>(mut front: Replay<'a>, tail: &'a Replay) -> Replay<'a> {
    front
        .steps
        .push(Box::new(move |e, stamp| tail.run(e, stamp)));
    front.labels.extend(&tail.labels);
    front.calls += tail.calls;
    front.bytes += tail.bytes;
    front.status.extend(tail.status.iter().cloned());
    front.outputs.extend(tail.outputs.iter().cloned());
    front
}

// Record actual writes after clearing centres, then inspect original
// point/layer IDs, exact reverse-Z bits and resolved linear RGBA bytes.
fn check(
    app: &mut App,
    gpu: &RenderResources,
    name: &str,
    path: &str,
    replay: &Replay,
    scratch: &Scratch,
    surfaces: &[SurfaceCheck],
) -> Vec<Vec<u8>> {
    let mut e = gpu.0.create_command_encoder(&default());
    e.clear_buffer(&scratch.centres, 0, None);
    // Leave the preceding records intact to expose missing clears on rejection.
    gpu.1.submit([e.finish()]);
    let before = Instant::now();
    let mut e = gpu.0.create_command_encoder(&default());
    replay.run(&mut e, &mut |_| {});
    gpu.1.submit([e.finish()]);
    app.update();
    let first = before.elapsed().as_nanos();
    for status in &replay.status {
        assert_eq!(words(gpu, status), [0]);
    }
    let centres = read::<Vec4>(gpu, &scratch.centres);
    let skinned = centres.iter().filter(|p| p.w != 0.).count();
    let half = centres.len() / 2;
    if path == "posed" || path == "hierarchy" {
        let hidden = name == "outside" || (path == "hierarchy" && name == "wall");
        assert_eq!(skinned, if hidden { half } else { 2 * half });
    }
    let records = read::<[u32; 6]>(gpu, &scratch.records[0]);
    let mut result = Vec::new();
    for (slot, surface) in surfaces.iter().enumerate() {
        let start = scratch.starts[slot] as usize;
        let end = scratch
            .starts
            .get(slot + 1)
            .map_or(centres.len(), |v| *v as usize);
        let n = end - start;
        let mut used = vec![[false; 2]; n];
        let mut samples = [0; 2];
        let owners = read_buffer(gpu, &surface.compact);
        for key in owners.as_chunks::<8>().0 {
            let [depth, owner] = bytemuck::pod_read_unaligned::<[u32; 2]>(key);
            if owner == 0 {
                assert_eq!(depth, (-1f32).to_bits());
                continue;
            }
            let rank = owner as usize - 1;
            let layer = rank % 2;
            assert_eq!(depth, records[2 * start + layer * n + rank / 2][4]);
            used[rank / 2][layer] = true;
            samples[layer] += 1;
        }
        result.push(owners);
        let headers = words(gpu, &surface.headers);
        let &[offset, count] = headers.last_chunk::<2>().unwrap();
        let bytes = u64::from(offset + count) * 4;
        assert!(bytes <= surface.ids);
        let unique = used.iter().filter(|p| p[0] || p[1]).count();
        if slot == 0 {
            assert_eq!(unique == 0, matches!(name, "wall" | "outside"));
        }
        for layer in 0..2 {
            let base = 2 * start + layer * n;
            let raster = records[base..base + n]
                .iter()
                .filter(|r| r[2] > r[0] && r[3] > r[1])
                .count();
            let winners = used.iter().filter(|p| p[layer]).count();
            let hits = samples[layer];
            eprintln!(
                "work,{name},{path},{slot},{layer},{n},{skinned},{raster},{unique},{winners},{hits},{bytes},{},{first}",
                surface.ids
            );
        }
    }
    let output = read_buffer(gpu, &replay.outputs[0]);
    assert!(output.iter().any(|&b| b != 0));
    result.push(output);
    result
}

#[test]
#[ignore = "supervised release Stage 7 image and timing checks with vanilla assets"]
fn profile_verify_culling() {
    profile(run_verification);
}

fn opaque_page(size: UVec2, name: &str, wall: u32) -> Vec<[u32; 4]> {
    (0..size.element_product())
        .map(|i| {
            let column = i % size.x;
            if column >= wall {
                [0; 4]
            } else if name == "door" && (43..80).contains(&column) {
                [0, 1f32.to_bits(), 1f32.to_bits(), 1f32.to_bits()]
            } else {
                [1f32.to_bits(); 4]
            }
        })
        .collect()
}

fn posed_bounds(draws: &[Instance], bounds: &[BoneBounds]) -> Vec<Character> {
    draws
        .iter()
        .zip(bounds)
        .map(|(d, b)| Character::posed(d, b))
        .collect()
}

fn make_scene<'a>(draws: &'a [Instance], bounds: &[BoneBounds], size: UVec2) -> Scene<'a> {
    let camera = Camera::new(size, Vec3::Y * 28., Vec3::Z * 90.);
    Scene::new(
        draws,
        posed_bounds(draws, bounds),
        vec![View::new(camera, vec![true; draws.len()])],
    )
}

fn compare(
    app: &mut App,
    gpu: &RenderResources,
    name: &str,
    all: &Replay,
    variants: &[(&str, &Replay)],
    scratch: &Scratch,
    surfaces: &[SurfaceCheck],
) {
    let expected = check(app, gpu, name, "all", all, scratch, surfaces);
    for &(label, replay) in variants {
        let actual = check(app, gpu, name, label, replay, scratch, surfaces);
        for (index, (a, b)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(a.len(), b.len());
            if let Some(byte) = a.iter().zip(b).position(|(x, y)| x != y) {
                panic!("{name}/{label}, surface or resolve {index} differs at byte {byte}");
            }
        }
    }
}

fn running_cowboy() -> (VoxelModelAsset, AnimationClip) {
    let root =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let xml = |name| std::fs::read_to_string(root.join(format!("{name}.xml"))).unwrap();
    let model = parse_voxel_model(&xml("soldier_cowboy_pink")).unwrap();
    let anim = parse_animation_asset(&xml("soldier_animations")).unwrap();
    let clip = &anim.clips[anim.name_to_index["running"]];
    (model, clip.clone())
}

fn pairs<'a>(
    model: &'a VoxelModelAsset,
    clip: &'a AnimationClip,
) -> impl Iterator<Item = (&'static str, [Instance; 2], u32)> + 'a {
    [
        ("overlap", -3., 0),
        ("cropped", -37., 0),
        ("outside", -80., 0),
        ("wall", -23., 188),
        ("door", -23., 188),
        ("reveal", -3., 0),
    ]
    .into_iter()
    .map(move |(name, x, wall)| {
        let draws = [
            pose(
                model,
                clip,
                if name == "reveal" { 0.19 } else { 0.35 },
                Vec3::new(x, 0., 3.),
            ),
            pose(model, clip, 0.11, Vec3::X * 10.),
        ];
        (name, draws, wall)
    })
}

fn run_verification(app: &mut App, pipes: &Pipelines) {
    let gpu = &pipes.renderer.gpu;
    let (model, ref clip) = running_cowboy();
    let points = &model.points;
    let bounds = [BoneBounds::new(points), BoneBounds::new(points)];
    let motion = coarse::Motion::new(&model, &[clip]).unwrap();
    let verification = Verification::new(pipes);
    let size = UVec2::splat(320);
    let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
    let slots = [0, 1].map(|_| Instance::new(0..points.len()));
    let scratch = Scratch::new(&pipes.renderer, points, &slots, 1);
    for (name, draws, wall) in pairs(&model, clip) {
        let scene = || make_scene(&draws, &bounds, size);
        let mut s = scene();
        let spheres: Vec<_> = draws
            .iter()
            .zip(&bounds)
            .map(|(draw, b)| coarse::Bound::new(draw, b, Some(motion)))
            .collect();
        s.coarse = Some(coarse::select(&s.views, &spheres));
        assert_eq!(s.counts(0).0, if name == "outside" { 1 } else { 2 });
        let cpu = nanos(&|| {
            std::hint::black_box(Masks::build(&s.views, &posed_bounds(&draws, &bounds), true));
        });
        eprintln!("cpu,{name},{cpu},{}", s.visible.bits.len() * 4);
        let opaque = opaque_page(size, name, wall);
        let (tail, surfaces) = verification.finish(&s, points, &scratch, &opaque);
        let all = attach(s.replay(pipes, &scratch, Selection::All), &tail);
        let posed = attach(s.replay(pipes, &scratch, Selection::Cpu), &tail);
        let hierarchy = attach(
            depth::verify(pipes, &verification.depth, &scratch, scene(), &opaque),
            &tail,
        );

        let variants = [
            ("posed", &posed),
            (
                "sphere",
                &attach(s.replay(pipes, &scratch, Selection::Coarse), &tail),
            ),
            (
                "masked",
                &attach(s.replay(pipes, &scratch, Selection::Gpu), &tail),
            ),
            (
                "bones",
                &attach(
                    bones::verify(pipes, &verification.bone, &scratch, &s, points, &bounds),
                    &tail,
                ),
            ),
            (
                "clusters",
                &attach(
                    clusters::verify(pipes, &verification.cluster, &scratch, scene(), points),
                    &tail,
                ),
            ),
            ("hierarchy", &hierarchy),
        ];
        compare(app, gpu, name, &all, &variants, &scratch, &surfaces);
        if !pilot && name != "reveal" {
            let baseline = std::slice::from_ref(&all);
            measure(
                app,
                gpu,
                name,
                &[
                    ("all", baseline),
                    ("repeat", baseline),
                    ("posed", std::slice::from_ref(&posed)),
                    ("hierarchy", std::slice::from_ref(&hierarchy)),
                ],
            );
        }
    }
}
