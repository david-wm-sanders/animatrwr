//! Stage 7B. GPU frustum tests on the posed boxes selected by Stage 7A.
mod fixtures;
use super::*;

const SHADER: &str = include_str!("bones.wesl");

#[test]
fn bone_pass_bindings() {
    for flag in [None, Some("RANGES")] {
        let module = validate(SHADER, flag).unwrap();
        assert_eq!(
            kernel_bindings(&module, "test_bones"),
            [4, 10, 11, 12, 13, 14]
        );
        let mut skin = vec![2, 4, 5, 6, 7];
        let mut project = vec![0, 1, 2, 3, 5];
        if flag.is_some() {
            skin.extend([8, 9]);
            project.extend([8, 9]);
        }
        assert_eq!(kernel_bindings(&module, "skin_bones"), skin);
        assert_eq!(kernel_bindings(&module, "project_bones"), project);
    }
}

// Keep the CPU carrier separate from the per-view mask. Pad in world
// units after transforming each bind box, matching camera-facing quads.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Test {
    slot: u32,
    view: u32,
    occupied: u32,
    planes: u32,
    shift_radius: [f32; 4],
}

struct Layout {
    boxes: Vec<[[[f32; 4]; 2]; MAX_BONES]>,
    spans: Vec<[[u32; 2]; MAX_BONES]>,
    ids: Vec<u32>,
    occupied: Vec<u32>,
}

impl Layout {
    fn new(draws: &[Instance], points: &[VoxelPoint], bones: &[BoneBounds]) -> Self {
        let mut layout = Self {
            boxes: Vec::new(),
            spans: Vec::new(),
            ids: Vec::new(),
            occupied: Vec::new(),
        };
        for (draw, b) in draws.iter().zip(bones) {
            let mut local = [[[0.; 4]; 2]; MAX_BONES];
            let mut occupied = 0;
            let mut indices: [Vec<u32>; MAX_BONES] = std::array::from_fn(|_| Vec::new());
            for (id, p) in points[draw.points.clone()].iter().enumerate() {
                indices[p.bone_index as usize].push(count(id));
            }
            for &(bone, bounds) in b.bind_boxes() {
                local[bone] = [
                    bounds.center.extend(1.).to_array(),
                    bounds.half_extents.extend(0.).to_array(),
                ];
                occupied |= 1 << bone;
            }
            let spans = indices.map(|ids| {
                let span = [count(layout.ids.len()), count(ids.len())];
                layout.ids.extend(ids);
                span
            });
            layout.boxes.push(local);
            layout.spans.push(spans);
            layout.occupied.push(occupied);
        }
        layout
    }
}

pub(super) fn remaining(actor: &Character, view: &View) -> u32 {
    let Some(bounds) = actor.bounds else {
        return u32::from(coarse::ALL);
    };
    let affine = actor.world.affine();
    let centre = affine.transform_point3a(bounds.center).extend(1.);
    let mut bits = 0;
    for (i, p) in view.raster_planes.iter().enumerate() {
        let normal = bevy::math::Vec3A::from(p.truncate());
        let extent = (affine.matrix3.transpose() * normal)
            .abs()
            .dot(bounds.half_extents);
        if p.dot(centre) - extent <= 0.001 {
            bits |= 1 << i;
        }
    }
    bits
}

// No-frustum/invalid transforms stay visible. Seed both the camera row
// and the shared union for wholly interior draws so no test is issued.
struct Work {
    seed: Vec<u32>,
    tests: Vec<Test>,
}
impl Work {
    fn new(scene: &Scene, layout: &Layout, reduced: bool) -> Self {
        let slots = scene.draws.len();
        let mut seed = vec![0; slots * (scene.views.len() + 1)];
        let mut tests = Vec::new();
        for (v, view) in scene.views.iter().enumerate() {
            for (i, actor) in scene.actors.iter().enumerate() {
                if !scene.visible.has(v + 1, i) {
                    continue;
                }
                let occupied = layout.occupied[i];
                let planes = if reduced {
                    remaining(actor, view)
                } else {
                    u32::from(coarse::ALL)
                };
                if planes == 0 || actor.bounds.is_none() {
                    seed[(v + 1) * slots + i] = occupied;
                    seed[i] |= occupied;
                } else {
                    let shift = *view.camera.view.forward() * 2.5;
                    tests.push(Test {
                        slot: count(i),
                        view: count(v),
                        occupied,
                        planes,
                        shift_radius: shift.extend(coarse::padding(&scene.draws[i])).to_array(),
                    });
                }
            }
        }
        Self { seed, tests }
    }

    fn bounds(&self) -> u32 {
        self.tests.iter().map(|t| t.occupied.count_ones()).sum()
    }

    fn plane_limit(&self) -> u32 {
        self.tests
            .iter()
            .map(|t| t.occupied.count_ones() * t.planes.count_ones())
            .sum()
    }
}

pub(super) struct Kernels {
    test: ComputePipeline,
    skin: [ComputePipeline; 2],
    project: [ComputePipeline; 2],
}
impl Kernels {
    pub(super) fn new(gpu: &RenderResources) -> Self {
        let variants = |name| [None, Some("RANGES")].map(|flag| kernel(gpu, SHADER, name, flag));
        Self {
            test: kernel(gpu, SHADER, "test_bones", None),
            skin: variants("skin_bones"),
            project: variants("project_bones"),
        }
    }
}

// The resident and refreshed replays issue identical compute work.
// Queue writes precede the first GPU timestamp and count towards serial
// latency. World matrices are refreshed too, even on the static grid.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Lanes,
    Ranges,
    Refresh,
}

fn mask_pass<'a>(
    replay: &mut Replay<'a>,
    device: (&'a Pipelines, &'a Kernels),
    scene: &Scene,
    work: &Work,
    poses: &Buffer,
    boxes: &Buffer,
    refresh: bool,
) -> (Buffer, u64) {
    let (pipes, k) = device;
    let gpu = &pipes.renderer.gpu;
    let planes: Vec<_> = scene.views.iter().map(|v| v.raster_planes).collect();
    let worlds: Vec<_> = scene.draws.iter().map(|d| d.world).collect();
    let mut uploads = Vec::new();
    let mut input = |contents: &[u8]| {
        let buffer = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        });
        if refresh {
            uploads.push((buffer.clone(), contents.to_vec()));
        }
        buffer
    };
    let worlds = input(bytemuck::cast_slice(&worlds));
    let planes = input(bytemuck::cast_slice(&planes));
    let tests = input(bytemuck::cast_slice(&work.tests));
    let seed = input(bytemuck::cast_slice(&work.seed));
    let masks = gpu.0.create_buffer(&BufferDescriptor {
        label: None,
        size: seed.size(),
        mapped_at_creation: false,
        usage: BufferUsages::COPY_SRC | BufferUsages::COPY_DST | BufferUsages::STORAGE,
    });
    let upload = seed.size() + tests.size() + planes.size() + worlds.size();
    replay.bytes += upload + masks.size() + boxes.size() + poses.size();
    let test = bind(
        gpu,
        &k.test,
        &[
            (4, poses),
            (10, &planes),
            (11, &worlds),
            (12, boxes),
            (13, &tests),
            (14, &masks),
        ],
    );
    let groups = count(work.tests.len());
    let output = masks.clone();
    replay.labels.push(MASK);
    replay.calls += 1;
    replay.steps.push(Box::new(move |e, stamp| {
        for (b, data) in &uploads {
            gpu.1.write_buffer(b, 0, data);
        }
        e.copy_buffer_to_buffer(&seed, 0, &output, 0, seed.size());
        dispatch(e, &k.test, &test, UVec3::new(groups, 1, 1));
        stamp(e);
    }));
    (masks, upload)
}

struct Prepared<'a> {
    replay: Replay<'a>,
    masks: Option<Buffer>,
    upload: u64,
}

impl<'a> Prepared<'a> {
    fn new(
        pipes: &'a Pipelines,
        k: &'a Kernels,
        scratch: &Scratch,
        scene: &Scene,
        layout: &Layout,
        work: &Work,
        mode: Mode,
    ) -> Self {
        if work.tests.is_empty() {
            return Self {
                replay: scene.replay(pipes, scratch, Selection::Cpu),
                masks: None,
                upload: 0,
            };
        }
        let r = &pipes.renderer;
        let gpu = &r.gpu;
        let mut replay = Replay {
            bytes: scratch.points.size() + scratch.centres.size(),
            ..default()
        };
        let poses: Vec<_> = scene.draws.iter().map(|d| d.pose).collect();
        let poses = r.storage(bytemuck::cast_slice(&poses));
        let boxes = r.storage(bytemuck::cast_slice(&layout.boxes));
        let (masks, upload) = mask_pass(
            &mut replay,
            (pipes, k),
            scene,
            work,
            &poses,
            &boxes,
            mode == Mode::Refresh,
        );
        let ranged = mode == Mode::Ranges;
        let jobs: Vec<_> = scene
            .draws
            .iter()
            .enumerate()
            .filter(|(i, _)| scene.visible.has(0, *i))
            .map(|(i, d)| {
                [
                    count(d.points.start),
                    scratch.starts[i],
                    count(d.points.len()),
                    count(i),
                ]
            })
            .collect();
        let n = count(jobs.len());
        let jobs = r.storage(bytemuck::cast_slice(&jobs));
        replay.bytes += jobs.size();
        let lookup = ranged.then(|| {
            [
                r.storage(bytemuck::cast_slice(&layout.spans)),
                r.storage(bytemuck::cast_slice(&layout.ids)),
            ]
        });
        let mut inputs = vec![
            (2, &scratch.points),
            (4, &poses),
            (5, &masks),
            (6, &jobs),
            (7, &scratch.centres),
        ];
        if let Some([spans, ids]) = &lookup {
            replay.bytes += spans.size() + ids.size();
            inputs.extend([(8, spans), (9, ids)]);
        }
        let skin = &k.skin[usize::from(ranged)];
        let group = bind(gpu, skin, &inputs);
        let y = if ranged { count(MAX_BONES) } else { 1 };
        replay.labels.push(SKIN);
        replay.calls += 1;
        replay.steps.push(Box::new(move |e, stamp| {
            dispatch(e, skin, &group, UVec3::new(n, y, 1));
            stamp(e);
        }));
        scratch.project(
            &mut replay,
            pipes,
            scene.draws,
            &scene.views,
            &scene.visible,
            ProjectionMode::Bones {
                kernel: &k.project[usize::from(ranged)],
                masks: &masks,
                ranges: lookup.as_ref(),
            },
        );
        Self {
            replay,
            masks: Some(masks),
            upload,
        }
    }
}

pub(super) fn verify<'a>(
    pipes: &'a Pipelines,
    k: &'a Kernels,
    scratch: &Scratch,
    scene: &Scene,
    points: &[VoxelPoint],
    bounds: &[BoneBounds],
) -> Replay<'a> {
    let layout = Layout::new(scene.draws, points, bounds);
    let work = Work::new(scene, &layout, true);
    Prepared::new(pipes, k, scratch, scene, &layout, &work, Mode::Lanes).replay
}

// Compare against full projection, not just a second culling algorithm.
// Zero centres between checks to catch both uninitialised reads and writes
// to hidden slots. Do not include readback or validation in GPU intervals.
struct TrialB<'a> {
    pipes: &'a Pipelines,
    k: Kernels,
}

impl TrialB<'_> {
    fn check(
        &self,
        app: &mut App,
        name: &str,
        points: &[VoxelPoint],
        draws: &[Instance],
        views: Vec<View>,
        timed: bool,
    ) {
        let pipes = self.pipes;
        let r = &pipes.renderer;
        let gpu = &r.gpu;
        let bones: Vec<_> = draws
            .iter()
            .map(|d| BoneBounds::new(&points[d.points.clone()]))
            .collect();
        let actors = draws
            .iter()
            .zip(&bones)
            .map(|(d, b)| Character::posed(d, b))
            .collect();
        let scene = Scene::new(draws, actors, views);
        let layout = Layout::new(draws, points, &bones);
        let prepare = |reduced| Work::new(&scene, &layout, reduced);
        let all = prepare(false);
        let subset = prepare(true);
        let scratch = Scratch::new(r, points, draws, scene.views.len());
        let control = scene.replay(pipes, &scratch, Selection::All);
        let baseline = scene.replay(pipes, &scratch, Selection::Cpu);
        control.check(gpu);
        let centres = read::<Vec4>(gpu, &scratch.centres);
        let records: Vec<_> = scratch
            .records
            .iter()
            .map(|b| read_buffer(gpu, b))
            .collect();
        app.update();
        baseline.check(gpu);
        compare(gpu, &scratch, &records, name);
        let build =
            |work, ranged| Prepared::new(pipes, &self.k, &scratch, &scene, &layout, work, ranged);
        let five = build(&all, Mode::Lanes);
        let indicated = build(&subset, Mode::Lanes);
        let refreshed = build(&subset, Mode::Refresh);
        let ranges = build(&subset, Mode::Ranges);
        let mut expected = None;
        for (variant, path, work) in [
            ("five", &five, &all),
            ("reduced", &indicated, &subset),
            ("ranges", &ranges, &subset),
            ("refresh", &refreshed, &subset),
        ] {
            let cpu = nanos(&|| {
                std::hint::black_box(prepare(variant != "five"));
            });
            let mut e = gpu.0.create_command_encoder(&default());
            e.clear_buffer(&scratch.centres, 0, None);
            gpu.1.submit([e.finish()]);
            path.replay.check(gpu);
            let masks = path
                .masks
                .as_ref()
                .map_or_else(|| work.seed.clone(), |m| words(gpu, m));
            if let Some(ref reference) = expected {
                assert_eq!(&masks, reference, "{name} {variant}");
            } else {
                audit(name, &scene, &layout, &masks, &scratch, &records);
                expected = Some(masks.clone());
            }
            let got = read::<Vec4>(gpu, &scratch.centres);
            for (i, d) in draws.iter().enumerate() {
                for (j, point) in points[d.points.clone()].iter().enumerate() {
                    let id = scratch.starts[i] as usize + j;
                    let value = if masks[i] & (1 << point.bone_index) == 0 {
                        Vec4::ZERO
                    } else {
                        centres[id]
                    };
                    assert_eq!(got[id], value, "{name} {variant} centre {id}");
                }
            }
            compare(gpu, &scratch, &records, name);
            eprintln!(
                "bounds,{name},{variant},{},{},{},{},{cpu}",
                work.tests.len(),
                work.bounds(),
                work.plane_limit(),
                path.upload
            );
            app.update();
        }
        if timed {
            let ref_frames = std::slice::from_ref(&baseline);
            measure(
                app,
                gpu,
                name,
                &[
                    ("posed", ref_frames),
                    ("repeat", ref_frames),
                    ("five", std::slice::from_ref(&five.replay)),
                    ("reduced", std::slice::from_ref(&indicated.replay)),
                    ("ranges", std::slice::from_ref(&ranges.replay)),
                    ("refresh", std::slice::from_ref(&refreshed.replay)),
                ],
            );
        }
    }
}

pub(super) fn compare(gpu: &RenderResources, scratch: &Scratch, reference: &[Vec<u8>], name: &str) {
    for (v, buf) in scratch.records.iter().enumerate() {
        let got = read_buffer(gpu, buf);
        if let Some(i) = got.iter().zip(&reference[v]).position(|(x, y)| x != y) {
            panic!("{name} view {v} changed rank {}", i / 24);
        }
        assert_eq!(got.len(), reference[v].len());
    }
}

fn audit(
    name: &str,
    scene: &Scene,
    layout: &Layout,
    masks: &[u32],
    scratch: &Scratch,
    records: &[Vec<u8>],
) {
    let n = scene.draws.len();
    let mut union = vec![0; n];
    for (row, words) in masks.chunks_exact(n).enumerate() {
        let (_, points) = scene.counts(row);
        let mut visible = 0;
        let mut bones = 0;
        for (slot, &bits) in words.iter().enumerate() {
            assert_eq!(bits & !layout.occupied[slot], 0);
            if row > 0 {
                union[slot] |= bits;
            }
            for (bone, span) in layout.spans[slot].iter().enumerate() {
                if bits & (1 << bone) != 0 {
                    visible += span[1];
                    bones += 1;
                }
            }
        }
        eprintln!("bone_work,{name},{row},{points},{visible},{bones}");
    }
    assert_eq!(union, &masks[..n]);
    if name == "torso" {
        assert_ne!(union, layout.occupied);
    }
    if matches!(name, "second" | "raised-wide") {
        assert_eq!(union, layout.occupied);
    }
    if name == "invalid" {
        assert_eq!(union, layout.occupied);
    }
    for (v, data) in records.iter().enumerate() {
        let (counts, _) = samples(data, scene.views[v].camera.size, scene.draws);
        eprintln!("bone_samples,{name},{v},{counts:?}");
        if name == "outline" {
            assert_eq!(counts[2][0], 0);
            assert!(counts[2][1] > 0);
        }
        if matches!(name, "second" | "raised-wide") {
            assert_ne!(masks[n], masks[2 * n]);
        }
        for (slot, draw) in scene.draws.iter().enumerate() {
            let mut hidden = layout.occupied[slot] & !masks[(v + 1) * n + slot];
            while hidden != 0 {
                let bone = hidden.trailing_zeros() as usize;
                hidden &= hidden - 1;
                let [start, len] = layout.spans[slot][bone];
                for &id in &layout.ids[start as usize..(start + len) as usize] {
                    for layer in 0..2 {
                        let rank = scratch.starts[slot] as usize * 2
                            + layer * draw.points.len()
                            + id as usize;
                        assert_eq!(
                            data[rank * 24..rank * 24 + 24],
                            [0; 24],
                            "{name} hidden bone {bone}"
                        );
                    }
                }
            }
        }
    }
}
