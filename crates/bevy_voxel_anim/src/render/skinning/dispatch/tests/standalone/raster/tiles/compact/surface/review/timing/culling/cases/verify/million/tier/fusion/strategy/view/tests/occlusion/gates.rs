//! GPU gates for Stage 9.5. Never use a previous frame or a voxel as an occluder.
use super::*;

const OCCLUSION: &str = include_str!("occlusion.wesl");

#[test]
fn occlusion_variants_gate_before_pose_access() {
    for (flags, expected) in [
        ("DRAW_TABLE,POINT_RANGES", [0, 1, 2, 3, 15, 19]),
        ("DRAW_TABLE,POINT_RANGES,FUSED", [0, 2, 3, 14, 15, 19]),
    ] {
        let m = validate(OCCLUSION, Some(flags)).unwrap();
        assert_eq!(kernel_bindings(&m, "project_visible"), expected);
        assert_eq!(kernel_bindings(&m, "missing"), [11, 12]);
    }
}

pub(super) struct Job(ComputePipeline, BindGroup, UVec3);
impl Job {
    fn new(
        gpu: &RenderResources,
        p: &ComputePipeline,
        args: &[(u32, &Buffer)],
        groups: UVec3,
    ) -> Self {
        Self(p.clone(), bind(gpu, p, args), groups)
    }
    pub(super) fn run(&self, e: &mut Encoder) {
        dispatch(e, &self.0, &self.1, self.2);
    }
}

pub(super) struct Gates {
    pub(super) reduce: [Job; 2],
    pub(super) fine: Buffer,
    pub(super) coarse: Buffer,
    pub(super) select: [Job; 2],
    pub(super) missing: Option<Job>,
    pub(super) skin: Job,
    pub(super) project: Job,
    pub(super) fused: Option<Job>,
    pub(super) tests: Buffer,
    pub(super) params: Buffer,
    pub(super) poses: Buffer,
}

pub(super) fn queries(scene: &Scene) -> Vec<[u32; 6]> {
    let camera = &scene.views[0].camera;
    scene
        .actors
        .iter()
        .enumerate()
        .map(|(slot, actor)| {
            if !scene.visible.has(1, slot) {
                return [u32::MAX; 6];
            }
            let [x, y, right, bottom, z] = depth::query(actor, camera);
            // Preserve the uncertain/near-plane sentinel. Include the entire
            // Standard contour beyond the conservative billboard bounds.
            if x >= right || y >= bottom {
                return [0, 0, 0, 0, 0, count(slot)];
            }
            [
                x.saturating_sub(4),
                y.saturating_sub(4),
                (right + 4).min(camera.size.x),
                (bottom + 4).min(camera.size.y),
                z,
                count(slot),
            ]
        })
        .collect()
}

fn work(scene: &Scene, scratch: &Scratch) -> (Vec<[u32; 5]>, Vec<[u32; 2]>) {
    let mut jobs = Vec::new();
    let mut ranges = Vec::new();
    for (i, d) in scene.draws.iter().enumerate() {
        let len = count(d.points.len());
        for base in (0..len).step_by(2048) {
            jobs.push([
                count(d.points.start) + base,
                scratch.starts[i] + base,
                (len - base).min(2048),
                count(i),
                count(i),
            ]);
        }
        for base in (0..len).step_by(128) {
            ranges.push([count(i), base]);
        }
    }
    (jobs, ranges)
}

impl Gates {
    pub(super) fn new(
        pipes: &Pipelines,
        scratch: &Scratch,
        scene: &Scene,
        opaque: &Buffer,
        earlier: Option<&Buffer>,
    ) -> Self {
        let renderer = &pipes.renderer;
        let gpu = &renderer.gpu;
        let size = scene.views[0].camera.size;
        let stride = count(scene.visible.stride);
        let actors = count(scene.draws.len());
        let pyramid = depth::DepthPipes::new(gpu);
        let grid = |side: u32| UVec3::new(size.x.div_ceil(side), size.y.div_ceil(side), 1);
        let info = renderer.storage(bytemuck::cast_slice(&[size.x, size.y, stride, 1]));
        let tests = writable(gpu, 24 * u64::from(actors));
        let level = |side| writable(gpu, 4 * u64::from(grid(side).element_product()));
        let fine = level(8);
        let coarse = level(32);
        let reduce = [
            Job::new(
                gpu,
                &pyramid.fine,
                &[(0, &info), (1, opaque), (2, &fine)],
                grid(8),
            ),
            Job::new(
                gpu,
                &pyramid.coarse,
                &[(0, &info), (2, &fine), (3, &coarse)],
                grid(256),
            ),
        ];
        let line = |x| UVec3::new(x, 1, 1);
        let select = [false, true].map(|wide| {
            let mut inputs = vec![(0, &info), (2, &fine), (4, &tests), (5, &scratch.masks)];
            if wide {
                inputs.push((3, &coarse));
            }
            Job::new(
                gpu,
                &pyramid.select[usize::from(wide)],
                &inputs,
                line(actors.div_ceil(64)),
            )
        });
        let missing = earlier.map(|previous| {
            let p = kernel(gpu, OCCLUSION, "missing", Some("DRAW_TABLE"));
            Job::new(
                gpu,
                &p,
                &[(11, previous), (12, &scratch.masks)],
                line(stride.div_ceil(64)),
            )
        });

        let (jobs, ranges) = work(scene, scratch);
        let poses = writable(
            gpu,
            u64::from(actors) * size_of::<[Mat4; MAX_BONES]>() as u64,
        );
        let params = writable(gpu, u64::from(actors) * size_of::<Draw>() as u64);
        let skin = Job::new(
            gpu,
            &pipes.masked_skin,
            &[
                (0, &scratch.points),
                (1, &poses),
                (2, &renderer.storage(bytemuck::cast_slice(&jobs))),
                (3, &scratch.centres),
                (4, &scratch.masks),
            ],
            line(count(jobs.len())),
        );
        let groups = line(count(ranges.len()));
        let ranges = renderer.storage(bytemuck::cast_slice(&ranges));
        let projector = |flags, input| {
            let p = kernel(gpu, OCCLUSION, "project_visible", Some(flags));
            Job::new(
                gpu,
                &p,
                &[
                    (0, &params),
                    input,
                    (2, &scratch.points),
                    (3, &scratch.records[0]),
                    (15, &scratch.masks),
                    (19, &ranges),
                ],
                groups,
            )
        };
        let project = projector("DRAW_TABLE,POINT_RANGES", (1, &scratch.centres));
        let fused = (actors == 1).then(|| projector("DRAW_TABLE,POINT_RANGES,FUSED", (14, &poses)));
        Self {
            reduce,
            fine,
            coarse,
            select,
            missing,
            skin,
            project,
            fused,
            tests,
            params,
            poses,
        }
    }
}
