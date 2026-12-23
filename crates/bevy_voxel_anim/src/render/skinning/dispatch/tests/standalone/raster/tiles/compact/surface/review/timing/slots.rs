//! Hold the view, 4x samples, point effects and tile IDs fixed. Extra
//! capacity is real allocated headroom, never extra pixels to shade.
use super::*;

const DECODE: &str = include_str!("slots.wesl");

#[test]
fn direct_storage_bindings() {
    for flag in ["NARROW", "WIDE"] {
        let raster = validate(SOURCE, Some(flag)).unwrap();
        assert_eq!(kernel_bindings(&raster, "shade_lists"), [0, 3, 5, 8, 9, 11]);
        let decode = validate(DECODE, Some(flag)).unwrap();
        let bindings = kernel_bindings(&decode, "resolve_surface");
        if flag == "NARROW" {
            assert_eq!(bindings, [0, 1, 2]);
        } else {
            assert_eq!(bindings, [0, 2]);
        }
    }
}

struct Format {
    raster: ComputePipeline,
    resolve: ComputePipeline,
    narrow: bool,
}

impl Format {
    fn new(gpu: &RenderResources, flag: &str) -> Self {
        Self {
            raster: kernel(gpu, SOURCE, "shade_lists", Some(flag)),
            resolve: kernel(gpu, DECODE, "resolve_surface", Some(flag)),
            narrow: flag == "NARROW",
        }
    }

    fn replay<'a>(&'a self, trial: &'a Trial, frame: &'a Frame, bytes: u64) -> Replay<'a> {
        let gpu = &trial.renderer.gpu;
        let mut replay = Replay::default();
        let params = uniform(gpu, &[motion::sweep(2.5)[1], motion::sweep(2.5)[2]]);
        let lists = trial.flat.prepare_level(
            &trial.renderer,
            frame,
            1 << 20,
            None,
            PointProjection::Sweep(&trial.alternate_projection, &params),
        );
        let surface = storage(gpu, bytes);
        let n = frame.size.element_product();
        let image = storage(gpu, u64::from(n) * 16);
        let b = &frame.batches[0];
        let shade = bind(
            gpu,
            &self.raster,
            &[
                (0, &b.params),
                (3, &lists.records),
                (5, &lists.headers),
                (8, &lists.ids),
                (9, &surface),
                (11, &lists.status),
            ],
        );
        let mut inputs = vec![(0, &surface), (2, &image)];
        if self.narrow {
            inputs.push((1, &lists.records));
        }
        let decode = bind(gpu, &self.resolve, &inputs);
        replay.status.push(lists.status.clone());
        replay.outputs.push(image.clone());
        replay.bytes = b.points.size()
            + b.poses.size()
            + b.params.size()
            + params.size()
            + lists.records.size()
            + list_bytes(&lists)
            + lists.status.size()
            + bytes
            + image.size();
        replay.calls = 7;
        replay.labels.extend([PROJECT_VIEW, BIN, SHADE_VIEW]);
        replay.steps.push(Box::new(move |e, stamp| {
            e.clear_buffer(&lists.status, 0, None);
            e.clear_buffer(&lists.cursors, 0, None);
            dispatch(
                e,
                &lists.projector,
                &lists.projection[0],
                UVec3::new(b.count.div_ceil(THREADS), 1, 1),
            );
            stamp(e);
            for i in COUNT..=SCATTER {
                trial.flat.step(e, &lists, i);
            }
            stamp(e);
            dispatch(e, &self.raster, &shade, lists.dispatch[SHADE - 1]);
            stamp(e);
        }));
        replay.pass(RESOLVE, &self.resolve, decode, n.div_ceil(128));
        replay
    }
}

pub(super) fn compare(
    app: &mut App,
    trial: &Trial,
    cowboy: &VoxelModelAsset,
    clip: &AnimationClip,
) {
    let gpu = &trial.renderer.gpu;
    let [wide, narrow_format] = ["WIDE", "NARROW"].map(|flag| Format::new(gpu, flag));
    let mut renderer = trial.renderer.clone();
    let draw = pose(
        cowboy,
        clip,
        (2.5 * clip.speed).rem_euclid(clip.end_time),
        Vec3::ZERO,
    );
    for (name, size) in [("slots320", UVec2::splat(320)), ("slots800", STILLS)] {
        let cam = Camera::new(size, TARGET, Vec3::new(14., 9., 88.));
        let frame = cam.frame(&mut renderer, &cowboy.points, &draw, true);
        let (cloud, fx) = trial.projected_surface(&frame, Pathway::Flat, motion::sweep(2.5));
        let expected = trial.resolve(&cloud, &cloud, [fx, OFF]);
        let n = u64::from(size.element_product() * SAMPLES);
        let wide = [wide.replay(trial, &frame, n * 16)];
        let narrow = [narrow_format.replay(trial, &frame, n * 8)];
        let reserved = [narrow_format.replay(trial, &frame, n * 16)];
        for replay in [&wide, &narrow, &reserved] {
            let image = replay[0].check(gpu);
            assert!(
                image[0]
                    .iter()
                    .zip(&expected)
                    .all(|(a, b)| a.abs_diff_eq(*b, 2e-6))
            );
        }
        measure(
            app,
            gpu,
            name,
            &[
                ("wide", &wide),
                ("repeat", &wide),
                ("compact", &narrow),
                ("reserve", &reserved),
            ],
        );
    }
}
