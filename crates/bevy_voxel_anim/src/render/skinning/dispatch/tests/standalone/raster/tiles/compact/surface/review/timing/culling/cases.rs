//! Correctness first. Keep control, CPU and GPU allocations independent
//! during transitions so that one path cannot seed another's centres.
use super::*;
use bevy_rwr_assets::VoxelPosition;

struct Scene<'a> {
    draws: &'a [Instance],
    actors: Vec<Character>,
    views: Vec<View>,
    eligible: Masks,
    visible: Masks,
}

impl<'a> Scene<'a> {
    fn new(draws: &'a [Instance], actors: Vec<Character>, views: Vec<View>) -> Self {
        let eligible = Masks::build(&views, &actors, false);
        let visible = Masks::build(&views, &actors, true);
        Self {
            draws,
            actors,
            views,
            eligible,
            visible,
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
        let issued = if path == Selection::Cpu {
            &self.visible
        } else {
            &self.eligible
        };
        scratch.skin(&mut replay, pipes, self.draws, issued, masked);
        scratch.project(&mut replay, pipes, self.draws, &self.views, issued, masked);
        replay
    }

    fn counts(&self, row: usize) -> (usize, usize) {
        self.draws
            .iter()
            .enumerate()
            .filter(|(i, _)| self.visible.has(row, *i))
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
        let gpu_replay = scene.replay(pipes, masked, Selection::Gpu);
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
        for replay in [&all, &cpu_replay, &gpu_replay] {
            let start = Instant::now();
            replay.check(gpu);
            app.update();
            elapsed.push(start.elapsed().as_nanos());
        }
        assert_eq!(words(gpu, &masked.masks), scene.visible.bits, "{name}");
        let (actors, points) = scene.counts(0);
        eprintln!("union,{name},{actors},{points},{elapsed:?}");
        let expected = read_buffer(gpu, &control.centres);
        for scratch in [cpu, masked] {
            let centres = read_buffer(gpu, &scratch.centres);
            if name == "empty" {
                assert!(centres.iter().all(|&byte| byte == 0));
            }
            for (i, draw) in scene.draws.iter().enumerate() {
                if scene.visible.has(0, i) {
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
            let counts = samples(&data, view.camera.size, scene.draws);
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
                    ("gpu", std::slice::from_ref(&gpu_replay)),
                ],
            );
        }
    }
}

// Identical 24-byte records imply identical sample bounds, original
// ranks, depth bits and RGBA. Count once outside timings using Classic's
// four sample locations and the flat rasteriser's greater-rank tie break.
// Each pair reports main / outline: footprints, winners, winning samples.
fn samples(data: &[u8], size: UVec2, draws: &[Instance]) -> [[usize; 2]; 3] {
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
    result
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
    for (name, view, timed) in [
        ("full", full, true),
        ("partial", partial, true),
        ("pan", pan, false),
        ("empty", turn, true),
        ("reveal", full, false),
    ] {
        let scene = Scene::new(draws, pose(), vec![grid_view(view, n)]);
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
        if timed {
            let nanos = |task: &dyn Fn()| {
                let start = Instant::now();
                for _ in 0..200 {
                    task();
                }
                start.elapsed().as_nanos() / 200
            };
            let bounds = nanos(&|| {
                std::hint::black_box(pose());
            });
            let select = nanos(&|| {
                std::hint::black_box(Masks::build(&scene.views, &scene.actors, true));
            });
            eprintln!("host,{name},{bounds},{select}");
        }
        single.check(app, pipes, name, &scene, timed);
    }
    drop(single);
    let views = [-490., 490.].map(|x| grid_view(Transform::from_xyz(x, 45., 40.), n));
    let scene = Scene::new(draws, pose(), Vec::from(views));
    assert!(scene.counts(1).0 > 0 && scene.counts(2).0 > 0);
    assert_eq!(scene.counts(0).0, scene.counts(1).0 + scene.counts(2).0);
    Comparison::new(pipes, points, draws, 2).check(app, pipes, "disjoint", &scene, true);
}

pub(super) fn run(app: &mut App, pipes: &Pipelines) {
    small(app, pipes);
    if std::env::var_os("RWR_RASTER_PILOT").is_some() {
        return;
    }
    let mut roster = None;
    grid::visit(|name, _, _, points, draws| {
        if name == "full-main" {
            roster = Some((points.to_vec(), draws.to_vec()));
        } else {
            let (points, full) = roster.take().unwrap();
            let reference: Vec<_> = draws.iter().map(|d| d.points.start).collect();
            grids(app, pipes, &points, &full, &reference);
        }
    });
}
