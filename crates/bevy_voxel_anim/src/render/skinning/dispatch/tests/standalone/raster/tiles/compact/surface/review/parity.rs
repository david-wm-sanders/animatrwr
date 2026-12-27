//! Stage 6C. Verification only. Keep the original 16-byte gather as the
//! oracle, then feed the compositor hits decoded from 8-byte winners.
use super::*;
use crate::{PoseSampler, RotationMethod, RotationSettings, proximity::CameraCapsule};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DepthOwner {
    depth: f32,
    owner: u32,
}

impl DepthOwner {
    fn rank(self, count: u32) -> u32 {
        if self.owner == 0 {
            assert_eq!(self.depth, -1.);
            return 0;
        }
        assert!((0.0..=1.0).contains(&self.depth));
        let id = self.owner - 1;
        assert!(id / 2 < count);
        1 + id / 2 + (id & 1) * count
    }
}

#[test]
fn compact_rank_keeps_zero_depth_and_layer_order() {
    assert_eq!(size_of::<DepthOwner>(), 8);
    assert_eq!(size_of::<Hit>(), 16);
    let rank = |owner| DepthOwner { depth: 0., owner }.rank(3);
    assert_eq!([1, 2, 3, 4, 5, 6].map(rank), [1, 4, 2, 5, 3, 6]);
    assert_eq!(
        DepthOwner {
            depth: -1.,
            owner: 0
        }
        .rank(3),
        0
    );
}

struct Bridge {
    pack: ComputePipeline,
    unpack: [ComputePipeline; 2],
}

impl Bridge {
    fn new(gpu: &RenderResources) -> Self {
        Self {
            pack: kernel(gpu, EFFECTS, "pack_surface", None),
            unpack: [None, Some("FUSED")].map(|flag| kernel(gpu, EFFECTS, "unpack_surface", flag)),
        }
    }

    fn gather(
        &self,
        trial: &Trial,
        frame: &Frame,
        path: Pathway,
        collection: Collection,
    ) -> Surface {
        let gpu = &trial.renderer.gpu;
        let mut records = None;
        let mut control = trial.inspect_surface(frame, path, collection, |fine, _, _| {
            records = Some(fine.records.clone());
        });
        let records = records.unwrap();
        let b = &frame.batches[0];
        let n = u32::try_from(control.hits.len()).unwrap();
        let groups = UVec3::new(n.div_ceil(128), 1, 1);
        let compact = storage(gpu, u64::from(n) * 8);
        let data = storage(gpu, control.data.size());
        let mut encoder = gpu.0.create_command_encoder(&default());
        let inputs = [(0, &b.params), (5, &frame.winners), (16, &compact)];
        dispatch(
            &mut encoder,
            &self.pack,
            &bind(gpu, &self.pack, &inputs),
            groups,
        );
        let unpack = &self.unpack[usize::from(frame.centres.is_none())];
        let mut inputs = vec![(0, &b.params), (3, &records), (7, &data), (16, &compact)];
        if let Some(centres) = &frame.centres {
            inputs.push((1, centres));
        }
        dispatch(&mut encoder, unpack, &bind(gpu, unpack, &inputs), groups);
        gpu.1.submit([encoder.finish()]);

        let winners = read::<DepthOwner>(gpu, &compact);
        assert_eq!(winners.len(), control.pixels.len());
        for (hit, pixel) in winners.into_iter().zip(&control.pixels) {
            assert_eq!(hit.rank(b.count), pixel.owner);
            if hit.owner != 0 {
                assert_eq!(hit.depth.to_bits(), pixel.depth.to_bits());
            }
        }
        let decoded = read::<Hit>(gpu, &data);
        assert_eq!(decoded.len(), control.hits.len());
        for (hit, expected) in decoded.iter().zip(&control.hits) {
            assert_eq!(hit, expected);
        }
        control.data = data;
        control
    }
}

struct Comparison<'a> {
    staged: Trial,
    fused: &'a mut Trial,
    bridge: Bridge,
}

type Pair = [Vec<Vec4>; 2];

impl Comparison<'_> {
    fn scene(
        &mut self,
        name: &str,
        cam: &Camera,
        actors: &[(&VoxelModelAsset, Instance)],
        paths: [Pathway; 2],
        fx: [Effect; 2],
    ) -> Pair {
        assert!((1..=2).contains(&actors.len()));
        let mut clouds = Vec::new();
        let mut remaining = [OFF; 2];
        for (i, (model, draw)) in actors.iter().enumerate() {
            let staged = cam.frame(&mut self.staged.renderer, &model.points, draw, true);
            let fused = cam.frame(&mut self.fused.renderer, &model.points, draw, true);
            assert!(staged.centres.is_some() && fused.centres.is_none());
            let a = self
                .bridge
                .gather(&self.staged, &staged, paths[i], Collection::Posed);
            let (collection, uniform) = Collection::projected(fx[i]);
            let b = self.bridge.gather(self.fused, &fused, paths[i], collection);
            remaining[i] = uniform;
            let count = staged.batches[0].count;
            projection::check_samples(&a, &b, fx[i], count);
            // Draw-local owners must address this character's colours, even
            // when another draw in the view reuses the same numeric IDs.
            for (pixel, projected) in a.pixels.iter().zip(&b.pixels) {
                let expected = match pixel.owner {
                    0 => 0,
                    id if id > count => 0xff00_0000,
                    id => crate::point_buffer::pack_color(
                        model.points[(id - 1) as usize].color.to_f32_array(),
                    ),
                };
                assert_eq!(pixel.color, expected);
                if fx[i][2] == 0. {
                    assert_eq!(pixel.color, projected.color);
                }
            }
            clouds.push((a, b));
        }
        let last = clouds.last().unwrap();
        let before = self.staged.resolve(&clouds[0].0, &last.0, fx);
        let after = self.fused.resolve(&clouds[0].1, &last.1, remaining);
        projection::compare_image(name, &before, &after, fx.iter().any(|e| e[2] > 0.));
        if actors.len() == 2 && fx[0] == OFF {
            let rear = self.fused.resolve(&last.1, &last.1, [SOLID, OFF]);
            assert!(after.iter().eq(&rear));
        }
        [before, after]
    }
}

fn outputs(name: &str) -> [File; 2] {
    ["staged", "fused"].map(|variant| output(&format!("{variant}/{name}")))
}

fn save(files: &mut [File; 2], images: &Pair) {
    for (file, image) in files.iter_mut().zip(images) {
        write(file, image);
    }
}

fn sweep(
    app: &mut App,
    compare: &mut Comparison,
    cowboy: &VoxelModelAsset,
    clip: &AnimationClip,
    pilot: bool,
) {
    let cam = Camera::new(UVec2::splat(320), TARGET, Vec3::new(14., 9., 88.));
    let mut files = outputs("sweep");
    for tick in 0_u16..324 {
        if pilot && tick != 75 {
            continue;
        }
        app.update();
        let t = (f32::from(tick) / 30. * clip.speed).rem_euclid(clip.end_time);
        let progress = f32::from(tick.min(150).min(324 - tick)) / 30.;
        let name = format!("motion-{tick}");
        let images = compare.scene(
            &name,
            &cam,
            &[(cowboy, pose(cowboy, clip, t, Vec3::ZERO))],
            [Pathway::Flat; 2],
            [motion::sweep(progress), OFF],
        );
        if tick == 75 {
            save(&mut outputs(&name), &images);
        }
        save(&mut files, &images);
    }
}

fn flight(
    app: &mut App,
    compare: &mut Comparison,
    cowboy: &VoxelModelAsset,
    panda: &VoxelModelAsset,
    clip: &AnimationClip,
) {
    let front = CameraCapsule::from_model(cowboy);
    let offset = -Vec3::Z * 65.;
    let mut files = outputs("capsule");
    for tick in 0_u16..90 {
        app.update();
        let frame = f32::from(tick);
        let cam = Camera::new(
            UVec2::splat(192),
            TARGET + offset,
            Vec3::Z * (85. - 0.45 * frame),
        );
        let t = (frame / 30. * clip.speed).rem_euclid(clip.end_time);
        let distance = front.distance(&GlobalTransform::IDENTITY, cam.view.translation);
        let alpha = CameraCapsule::opacity(distance);
        let actors = [
            (cowboy, pose(cowboy, clip, t, Vec3::ZERO)),
            (panda, pose(panda, clip, t, offset)),
        ];
        let images = compare.scene(
            &format!("capsule-{tick}"),
            &cam,
            &actors,
            [Pathway::Regions, Pathway::Flat],
            [[alpha, 0., 0., 0.], SOLID],
        );
        save(&mut files, &images);
    }
}

fn frozen(app: &mut App, compare: &mut Comparison, model: &VoxelModelAsset, clip: &AnimationClip) {
    let cam = Camera::new(UVec2::splat(320), TARGET, Vec3::Z * 90.);
    // The viewer's bypass uploads identity matrices. Retain a snapshot
    // of each evaluated pose while a different frame reuses the renderer.
    for (name, method) in [
        ("bypass", None),
        ("arc", Some(RotationMethod::ShortestArc)),
        ("transport", Some(RotationMethod::LocalTransport)),
        ("slerp", Some(RotationMethod::CorrectedSlerp)),
    ] {
        app.update();
        let mut draw = Instance::new(0..model.points.len());
        if let Some(method) = method {
            let mut skeleton = crate::components::SkeletonData::default();
            PoseSampler::new(RotationSettings {
                method,
                ..default()
            })
            .sample_paused_pose(&mut skeleton, model, clip, clip.end_time * 0.377);
            draw.pose = skeleton.skin_matrices;
        }
        let snapshot = [(model, draw)];
        let first = compare.scene(name, &cam, &snapshot, [Pathway::Flat; 2], [SOLID, OFF]);
        save(&mut outputs(name), &first);
        let next = [(model, pose(model, clip, 0., Vec3::ZERO))];
        let other = compare.scene("advance", &cam, &next, [Pathway::Regions; 2], [HALF, OFF]);
        assert!(!first[0].iter().eq(&other[0]));
        let again = compare.scene("frozen", &cam, &snapshot, [Pathway::Flat; 2], [SOLID, OFF]);
        assert!(first.iter().eq(&again));
    }
}

pub(super) fn review(
    app: &mut App,
    fused: &mut Trial,
    [agent, panda, cowboy]: [&VoxelModelAsset; 3],
    clip: &AnimationClip,
) {
    let root = PathBuf::from(std::env::var_os("RWR_SURFACE_OUTPUT").unwrap());
    for dir in ["staged", "fused"] {
        std::fs::create_dir(root.join(dir)).unwrap();
    }
    let gpu = &fused.renderer.gpu;
    let staged = Trial::new(Rasteriser::on_device(
        fused.renderer.coverage,
        false,
        gpu.clone(),
    ));
    let bridge = Bridge::new(gpu);
    let mut compare = Comparison {
        staged,
        fused,
        bridge,
    };
    let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
    sweep(app, &mut compare, cowboy, clip, pilot);
    if pilot {
        return;
    }
    stills(agent, panda, clip, |name, cam, actors, path| {
        let second = if actors.len() == 1 { OFF } else { SOLID };
        for (suffix, fx) in [
            ("", [SOLID, second]),
            ("-half", [HALF, second.map(|x| x * 0.5)]),
            ("-mixed", [motion::sweep(2.5), SOLID]),
        ] {
            if suffix == "-mixed" && actors.len() == 1 {
                continue;
            }
            app.update();
            let label = format!("{name}-classic{suffix}-compute");
            let images = compare.scene(&label, cam, actors, [path; 2], fx);
            save(&mut outputs(&label), &images);
        }
    });
    flight(app, &mut compare, cowboy, panda, clip);
    frozen(app, &mut compare, cowboy, clip);
}
