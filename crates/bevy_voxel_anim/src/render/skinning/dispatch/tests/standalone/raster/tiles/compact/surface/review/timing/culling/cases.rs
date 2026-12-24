//! Correctness first. Keep the control and both trial allocations independent
//! during transitions so that one path cannot seed another's centres.
mod bones;
mod clusters;
mod depth;
mod verify;
use super::*;
use bevy_rwr_assets::VoxelPosition;

struct Scene<'a> {
    draws: &'a [Instance],
    actors: Vec<Character>,
    views: Vec<View>,
    eligible: Masks,
    visible: Masks,
    coarse: Option<Masks>,
}

impl<'a> Scene<'a> {
    fn new(draws: &'a [Instance], actors: Vec<Character>, views: Vec<View>) -> Self {
        Self::with_culling(draws, actors, views, true)
    }

    fn with_culling(
        draws: &'a [Instance],
        actors: Vec<Character>,
        views: Vec<View>,
        cull: bool,
    ) -> Self {
        let eligible = Masks::build(&views, &actors, false);
        let visible = Masks::build(&views, &actors, cull);
        Self {
            draws,
            actors,
            views,
            eligible,
            visible,
            coarse: None,
        }
    }

    fn replay<'p>(&self, pipes: &'p Pipelines, scratch: &Scratch, path: Selection) -> Replay<'p> {
        let mut replay = Replay {
            bytes: scratch.points.size() + scratch.centres.size(),
            ..default()
        };
        let masked = path == Selection::Gpu;
        if masked {
            scratch.visibility(
                &mut replay,
                pipes,
                &self.views,
                &self.actors,
                &self.eligible,
            );
        }
        let issued = match path {
            Selection::Cpu => &self.visible,
            Selection::Coarse => self.coarse.as_ref().unwrap(),
            Selection::All | Selection::Gpu => &self.eligible,
        };
        scratch.skin(&mut replay, pipes, self.draws, issued, masked);
        scratch.project(
            &mut replay,
            pipes,
            self.draws,
            &self.views,
            issued,
            if masked {
                ProjectionMode::Character
            } else {
                ProjectionMode::Normal
            },
        );
        replay
    }

    fn counts(&self, row: usize) -> (usize, usize) {
        self.count_with(&self.visible, row)
    }

    fn count_with(&self, mask: &Masks, row: usize) -> (usize, usize) {
        self.draws
            .iter()
            .enumerate()
            .filter(|(i, _)| mask.has(row, *i))
            .fold((0, 0), |(n, p), (_, d)| (n + 1, p + d.points.len()))
    }
}

struct Comparison([Scratch; 3]);

impl Comparison {
    fn new(pipes: &Pipelines, points: &[VoxelPoint], draws: &[Instance], views: usize) -> Self {
        Self(std::array::from_fn(|_| {
            Scratch::new(&pipes.renderer, points, draws, views)
        }))
    }

    fn check(&self, app: &mut App, pipes: &Pipelines, name: &str, scene: &Scene, timed: bool) {
        let gpu = &pipes.renderer.gpu;
        let [control, cpu, masked] = &self.0;
        let all = scene.replay(pipes, control, Selection::All);
        let cpu_replay = scene.replay(pipes, cpu, Selection::Cpu);
        let (label, path, selection) = match &scene.coarse {
            Some(coarse) => ("coarse", Selection::Coarse, coarse),
            None => ("gpu", Selection::Gpu, &scene.visible),
        };
        let trial = scene.replay(pipes, masked, path);
        // Invalidate only the skipped ranges on the empty turn. Retain
        // those bytes for the following reveal, including across warm-up.
        if name == "empty" {
            let mut encoder = gpu.0.create_command_encoder(&default());
            for scratch in [cpu, masked] {
                encoder.clear_buffer(&scratch.centres, 0, None);
            }
            gpu.1.submit([encoder.finish()]);
        }
        let mut elapsed = Vec::new();
        for replay in [&all, &cpu_replay, &trial] {
            let start = Instant::now();
            replay.check(gpu);
            app.update();
            elapsed.push(start.elapsed().as_nanos());
        }
        if path == Selection::Gpu {
            assert_eq!(words(gpu, &masked.masks), scene.visible.bits, "{name}");
        } else {
            let (n, p) = scene.count_with(selection, 0);
            eprintln!("coarse_union,{name},{n},{p}");
        }
        let (actors, points) = scene.counts(0);
        eprintln!("union,{name},{actors},{points},{elapsed:?}");
        let expected = read_buffer(gpu, &control.centres);
        for (scratch, required) in [(cpu, &scene.visible), (masked, selection)] {
            let centres = read_buffer(gpu, &scratch.centres);
            if name == "empty" {
                assert!(centres.iter().all(|&byte| byte == 0));
            }
            for (i, draw) in scene.draws.iter().enumerate() {
                if required.has(0, i) {
                    let start = control.starts[i] as usize * 16;
                    let range = start..start + draw.points.len() * 16;
                    assert!(
                        centres[range.clone()] == expected[range],
                        "{name}: centre slot {i}"
                    );
                }
            }
        }
        for (v, view) in scene.views.iter().enumerate() {
            let data = read_buffer(gpu, &control.records[v]);
            for scratch in [cpu, masked] {
                let other = read_buffer(gpu, &scratch.records[v]);
                if let Some(i) = data.iter().zip(other.iter()).position(|(a, b)| a != b) {
                    panic!("{name}, view {v}, rank {} differs", i / 24);
                }
                assert_eq!(data.len(), other.len());
            }
            let (n, p) = scene.counts(v + 1);
            let (counts, contributors) = samples(&data, view.camera.size, scene.draws);
            if let Some(masks) = &scene.coarse {
                scene.audit(name, v, masks, &expected, &contributors);
            }
            eprintln!("survivors,{name},{v},{n},{p},{counts:?}");
            app.update();
        }
        if timed {
            let baseline = std::slice::from_ref(&all);
            measure(
                app,
                gpu,
                name,
                &[
                    ("unculled", baseline),
                    ("repeat", baseline),
                    ("cpu", std::slice::from_ref(&cpu_replay)),
                    (label, std::slice::from_ref(&trial)),
                ],
            );
        }
    }
}

// Identical 24-byte records imply identical sample bounds, original
// ranks, depth bits and RGBA. Count once outside timings using Classic's
// four sample locations and the flat rasteriser's greater-rank tie break.
// Each pair reports main / outline: footprints, winners, winning samples.
fn samples(data: &[u8], size: UVec2, draws: &[Instance]) -> ([[usize; 2]; 3], Vec<bool>) {
    let mut winners = vec![[0u32; 2]; (size.x * size.y * SAMPLES) as usize];
    let mut result = [[0; 2]; 3];
    let mut layers = Vec::new();
    for draw in draws {
        for layer in 0..2 {
            layers.extend(std::iter::repeat_n(layer, draw.points.len()));
        }
    }
    assert_eq!(layers.len() * 24, data.len());
    for (id, bytes) in data.as_chunks::<24>().0.iter().enumerate() {
        let [x0, y0, x1, y1, depth, _] = bytemuck::pod_read_unaligned::<[u32; 6]>(bytes);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        result[0][layers[id]] += 1;
        for y in y0 / 256..y1.div_ceil(256) {
            for x in x0 / 256..x1.div_ceil(256) {
                for (lane, (dx, dy)) in [(96, 32), (224, 96), (32, 160), (160, 224)]
                    .into_iter()
                    .enumerate()
                {
                    if (x0..x1).contains(&(x * 256 + dx)) && (y0..y1).contains(&(y * 256 + dy)) {
                        let key = &mut winners[((y * size.x + x) * SAMPLES) as usize + lane];
                        *key = (*key).max([depth, count(id + 1)]);
                    }
                }
            }
        }
    }
    let mut used = vec![false; layers.len()];
    for [_, owner] in winners {
        if owner != 0 {
            let id = owner as usize - 1;
            result[2][layers[id]] += 1;
            if !used[id] {
                used[id] = true;
                result[1][layers[id]] += 1;
            }
        }
    }
    let mut start = 0;
    let contributors = draws
        .iter()
        .map(|draw| {
            let end = start + 2 * draw.points.len();
            let wins = used[start..end].iter().any(|&hit| hit);
            start = end;
            wins
        })
        .collect();
    (result, contributors)
}

fn small(app: &mut App, pipes: &Pipelines) {
    let points = [VoxelPoint {
        position: VoxelPosition::new(0, 0, 0).unwrap(),
        color: LinearRgba::RED,
        bone_index: 0,
    }];
    let bones = BoneBounds::new(&points);
    let mut draws = vec![Instance::new(0..1); 3];
    let comparison = Comparison::new(pipes, &points, &draws, 2);
    let view = |eligible| {
        View::new(
            Camera::new(UVec2::splat(128), Vec3::ZERO, Vec3::Z * 12.),
            eligible,
        )
    };
    // Same source page, independent live and frozen poses. Slot 2 is
    // ineligible for both views until recycled with no usable bounds.
    draws[1].pose[0] = Mat4::from_translation(Vec3::Y);
    draws[2].world = Mat4::from_translation(Vec3::X * 30.);
    for (name, x, expected) in [
        ("outside", 10., false),
        ("outline", 5.81, true),
        ("away", -30., false),
        ("return", 0., true),
    ] {
        draws[0].world = Mat4::from_translation(Vec3::X * x);
        if name == "away" {
            draws[0].pose[0] = Mat4::from_translation(-Vec3::Y);
        }
        let reuse = name == "return";
        if reuse {
            draws[2].world = Mat4::from_translation(Vec3::X * 2.);
        }
        let mut actors: Vec<_> = draws.iter().map(|d| Character::posed(d, &bones)).collect();
        if reuse {
            actors[2].bounds = None;
        }
        let scene = Scene::new(
            &draws,
            actors,
            vec![
                view(vec![true, false, reuse]),
                view(vec![false, true, false]),
            ],
        );
        assert_eq!(scene.visible.has(1, 0), expected);
        assert_eq!(scene.visible.has(1, 2), reuse);
        assert_eq!(scene.counts(2), (1, 1));
        comparison.check(app, pipes, name, &scene, false);
        if name == "outline" {
            let records = read::<[u32; 6]>(&pipes.renderer.gpu, &comparison.0[2].records[0]);
            assert_eq!(records[0], [0; 6]);
            assert_ne!(records[1][4], 0);
        }
    }
}

#[test]
fn shared_union_keeps_view_holes_and_uncullable_slots() {
    let mut actors: Vec<_> = (0..34)
        .map(|_| Character {
            world: GlobalTransform::from_translation(Vec3::X * 100.),
            bounds: Some(Aabb::from_min_max(-Vec3::ONE, Vec3::ONE)),
        })
        .collect();
    actors[0].bounds = None;
    actors[31].world = GlobalTransform::IDENTITY;
    actors[32].world = GlobalTransform::IDENTITY;
    let views = [[0, 31, 33], [31, 32, 33]].map(|slots| {
        View::new(
            Camera::new(UVec2::splat(128), Vec3::ZERO, Vec3::Z * 12.),
            (0..34).map(|i| slots.contains(&i)).collect(),
        )
    });
    let mask = Masks::build(&views, &actors, true);
    assert_eq!(mask.bits, [0x8000_0001, 1, 0x8000_0001, 0, 0x8000_0000, 1]);
}

fn grid_view(view: Transform, n: usize) -> View {
    let mut camera = Camera::new(UVec2::new(1920, 1080), Vec3::ZERO, Vec3::Z);
    camera.view = view;
    camera.projection.far = 7735.;
    View::new(camera, vec![true; n])
}

fn grids(
    app: &mut App,
    pipes: &Pipelines,
    points: &[VoxelPoint],
    draws: &[Instance],
    reference: &[usize],
    motion: Option<&[Option<coarse::Motion>]>,
) {
    let bones: Vec<_> = draws
        .iter()
        .map(|d| BoneBounds::new(&points[d.points.clone()]))
        .collect();
    let pose = || {
        draws
            .iter()
            .zip(&bones)
            .map(|(d, b)| Character::posed(d, b))
            .collect::<Vec<_>>()
    };
    let full = grid::camera(1.);
    let partial = grid::camera(0.3);
    let mut pan = partial;
    pan.translation += *partial.right() * 65.;
    let mut turn = full;
    turn.rotate_y(std::f32::consts::PI);
    let n = draws.len();
    let single = Comparison::new(pipes, points, draws, 1);
    let mut previous = Vec::new();
    let prepare = |views: Vec<View>, name: &str| {
        let mut scene = Scene::new(draws, pose(), views);
        if let Some(motion) = motion {
            let make = || {
                draws
                    .iter()
                    .zip(&bones)
                    .zip(motion)
                    .map(|((draw, b), m)| coarse::Bound::new(draw, b, *m))
                    .collect::<Vec<_>>()
            };
            let bounds = make();
            let select = || coarse::select(&scene.views, &bounds);
            scene.coarse = Some(select());
            let sphere = nanos(&|| {
                std::hint::black_box(make());
            });
            let classify = nanos(&|| {
                std::hint::black_box(select());
            });
            eprintln!("sphere_host,{name},{sphere},{classify}");
        }
        let bounds = nanos(&|| {
            std::hint::black_box(pose());
        });
        let select = nanos(&|| {
            std::hint::black_box(Masks::build(&scene.views, &scene.actors, true));
        });
        eprintln!("host,{name},{bounds},{select}");
        scene
    };
    for (name, view, timed) in [
        ("full", full, true),
        ("partial", partial, true),
        ("pan", pan, false),
        ("empty", turn, true),
        ("reveal", full, false),
    ] {
        let scene = prepare(vec![grid_view(view, n)], name);
        match name {
            "full" | "reveal" => assert_eq!(scene.counts(1), (274, 577_013)),
            "partial" => {
                let actual: Vec<_> = draws
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| scene.visible.has(1, *i))
                    .map(|(_, d)| d.points.start)
                    .collect();
                assert_eq!(actual, reference);
            }
            "empty" => assert_eq!(scene.counts(1), (0, 0)),
            "pan" => assert_ne!(scene.visible.bits, previous),
            _ => unreachable!(),
        }
        previous = scene.visible.bits.clone();
        single.check(app, pipes, name, &scene, timed);
    }
    drop(single);
    let views = [-490., 490.].map(|x| grid_view(Transform::from_xyz(x, 45., 40.), n));
    let scene = prepare(Vec::from(views), "disjoint");
    assert!(scene.counts(1).0 > 0 && scene.counts(2).0 > 0);
    assert_eq!(scene.counts(0).0, scene.counts(1).0 + scene.counts(2).0);
    Comparison::new(pipes, points, draws, 2).check(app, pipes, "disjoint", &scene, true);
}

fn nanos(task: &dyn Fn()) -> u128 {
    let start = Instant::now();
    for _ in 0..200 {
        task();
    }
    start.elapsed().as_nanos() / 200
}

pub(super) fn run(app: &mut App, pipes: &Pipelines) {
    small(app, pipes);
    roster(app, pipes, false);
}

pub(super) fn run_coarse(app: &mut App, pipes: &Pipelines) {
    edge_cases(app, pipes);
    roster(app, pipes, true);
}

fn roster(app: &mut App, pipes: &Pipelines, coarse: bool) {
    if std::env::var_os("RWR_RASTER_PILOT").is_some() {
        return;
    }
    let mut roster = None;
    let mut spheres = std::collections::HashMap::new();
    let mut build_ns = 0;
    let mut reference = Vec::new();
    grid::visit_with(
        |start, model, clip| {
            if coarse {
                let now = Instant::now();
                let sphere = coarse::Motion::new(model, &[clip]);
                build_ns += now.elapsed().as_nanos();
                assert!(spheres.insert(start, sphere).is_none());
            }
        },
        |name, _, _, points, draws| {
            if name == "full-main" {
                roster = Some((points.to_vec(), draws.to_vec()));
            } else {
                reference = draws.iter().map(|d| d.points.start).collect();
            }
        },
    );
    let (points, full) = roster.unwrap();
    let motion = coarse.then(|| {
        eprintln!(
            "precompute,{build_ns},{}",
            spheres.len() * size_of::<Option<coarse::Motion>>()
        );
        eprintln!(
            "fallbacks,{}",
            spheres.values().filter(|s| s.is_none()).count()
        );
        full.iter()
            .map(|draw| spheres.get(&draw.points.start).copied().flatten())
            .collect::<Vec<_>>()
    });
    grids(app, pipes, &points, &full, &reference, motion.as_deref());
}

// Validate plane omission against every submitted point. The control
// centres are read back after the checks, outside the measurement loop.
impl Scene<'_> {
    fn audit(&self, name: &str, v: usize, selection: &Masks, bytes: &[u8], contributors: &[bool]) {
        let (visible, points) = self.count_with(selection, v + 1);
        let (mut inside, mut extra, mut dropped, mut silent, mut planes) = (0, 0, 0, 0, 0);
        let mut start = 0;
        let centres: Vec<Vec4> = bytes
            .as_chunks::<16>()
            .0
            .iter()
            .map(|chunk| bytemuck::pod_read_unaligned(chunk))
            .collect();
        for (i, draw) in self.draws.iter().enumerate() {
            let end = start + draw.points.len();
            let keep = selection.has(v + 1, i);
            let posed = self.visible.has(v + 1, i);
            extra += usize::from(keep && !posed);
            dropped += usize::from(!keep && posed);
            assert!(keep || !contributors[i]);
            if keep {
                silent += usize::from(!contributors[i]);
                let bits = selection.planes[v * self.draws.len() + i];
                inside += usize::from(bits == 0);
                planes += bits.count_ones();
                coarse::verify(&self.views[v], draw, &centres[start..end], bits);
            }
            start = end;
        }
        eprintln!(
            "coarse_view,{name},{v},{visible},{points},{inside},{planes},{extra},{dropped},{silent}"
        );
    }
}

fn edge_cases(app: &mut App, pipes: &Pipelines) {
    use bevy_rwr_assets::{AnimationClip, Keyframe, parse_voxel_model};
    let model = parse_voxel_model(
        r#"<model>
      <voxels><voxel x="5" y="0" z="0" r="1" g="1" b="1"/></voxels>
      <skeletonVoxelBindings><group constraintIndex="0"><voxel index="0"/></group></skeletonVoxelBindings>
      <skeleton><particle id="0" x="0" y="0" z="0"/><particle id="1" x="5" y="0" z="0"/><stick a="0" b="1"/></skeleton>
    </model>"#,
    ).unwrap();
    let clip = |pivot: Vec3, tip: Vec3| AnimationClip {
        looped: false,
        end_time: 0.,
        speed: 1.,
        keyframes: vec![Keyframe {
            time: 0.,
            positions: vec![pivot, tip],
        }],
    };
    let raised = clip(Vec3::Y, Vec3::Y * 6.);
    let extended = clip(Vec3::ZERO, Vec3::X * 5.);
    let mut arc = extended.clone();
    arc.end_time = 1.;
    arc.keyframes.push(Keyframe {
        time: 1.,
        ..raised.keyframes[0].clone()
    });
    let motion = coarse::Motion::new(&model, &[&extended, &raised, &arc]).unwrap();
    let mut invalid = arc.clone();
    invalid.keyframes[1].positions.pop();
    assert!(coarse::Motion::new(&model, &[&invalid]).is_none());
    let bones = BoneBounds::new(&model.points);
    let mut arm = Instance::new(0..1);
    let comparison = Comparison::new(pipes, &model.points, std::slice::from_ref(&arm), 1);
    let mut arc_pose = None;
    let mut skeleton = crate::components::SkeletonData::default();
    // The production cross-fade blends both poses while retaining
    // the attached point's five-unit reach.
    for (name, pose, offset) in [
        ("outside", &extended, Vec3::X * 20.),
        ("outline", &extended, Vec3::X * 0.81),
        ("extended", &extended, Vec3::X * (-9.)),
        ("arc", &arc, Vec3::ZERO),
        ("blend", &raised, Vec3::ZERO),
        ("near-out", &extended, Vec3::new(-5., 0., 11.95)),
        ("near-in", &extended, Vec3::new(-5., 0., 11.85)),
        ("unsupported", &raised, Vec3::NEG_Y * 2.),
    ] {
        if name == "blend" {
            let sample = |clip| crate::animation::sample(clip, 0., false, false).unwrap();
            crate::PoseSampler::default().update_bones_blended(
                &mut skeleton,
                sample(&extended),
                sample(&raised),
                0.5,
                &model,
            );
        } else {
            crate::sample_paused_pose(&mut skeleton, &model, pose, pose.end_time * 0.5);
        }
        if name == "arc" {
            arc_pose = Some(skeleton.particle_positions.clone());
        }
        if name == "blend" {
            assert_eq!(arc_pose.as_ref(), Some(&skeleton.particle_positions));
        }
        arm.pose = skeleton.skin_matrices;
        arm.world = Mat4::from_translation(offset);
        let scope = (name != "unsupported").then_some(motion);
        let bound = coarse::Bound::new(&arm, &bones, scope);
        let view = View::new(
            Camera::new(UVec2::splat(128), Vec3::ZERO, Vec3::Z * 12.),
            vec![true],
        );
        let mut scene = Scene::new(
            std::slice::from_ref(&arm),
            vec![Character::posed(&arm, &bones)],
            vec![view],
        );
        let selection = coarse::select(&scene.views, &[bound]);
        assert_eq!(selection.has(1, 0), name != "outside");
        if name.starts_with("near-") {
            assert_ne!(selection.planes[0] & (1 << 4), 0);
        }
        if scope.is_none() {
            assert_eq!(selection.planes[0], coarse::ALL);
        }
        scene.coarse = Some(selection);
        comparison.check(app, pipes, name, &scene, false);
        let output = read::<[u32; 6]>(&pipes.renderer.gpu, &comparison.0[2].records[0]);
        assert_eq!(
            output[0][4] != 0,
            !matches!(name, "outside" | "outline" | "near-out"),
            "{name}"
        );
        if name == "outline" {
            assert_ne!(output[1][4], 0);
        }
    }
}
