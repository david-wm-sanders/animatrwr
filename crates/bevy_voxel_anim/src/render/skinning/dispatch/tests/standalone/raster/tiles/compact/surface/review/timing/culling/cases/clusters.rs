//! Stage 7C. Measure clustered dispatch and point remapping before
//! charging frustum rejection. Reuse the 7A CPU-selected characters.
mod fixtures;
mod layout;

use super::*;
use layout::{Layout, Method, Work};

const WIDTHS: [usize; 3] = [64, 32, 128];
const MAX_GROUPS: usize = 65_535;

fn shader(width: usize) -> String {
    include_str!("clusters.wesl").replace("GROUP_SIZE", &width.to_string())
}

pub(super) struct Kernels {
    width: usize,
    skin: [ComputePipeline; 2],
    project: [ComputePipeline; 2],
}

impl Kernels {
    pub(super) fn new(gpu: &RenderResources, width: usize) -> Self {
        let source = shader(width);
        let variants = |name| [None, Some("MASK")].map(|flag| kernel(gpu, &source, name, flag));
        Self {
            width,
            skin: variants("skin_clusters"),
            project: variants("project_clusters"),
        }
    }
}

pub(super) fn verify<'a>(
    pipes: &'a Pipelines,
    k: &'a Kernels,
    scratch: &Scratch,
    scene: Scene<'a>,
    points: &[VoxelPoint],
) -> Replay<'a> {
    let data = Layout::new(points, scene.draws, k.width, true);
    let work = Work::new(&scene, &data, Method::List, MAX_GROUPS).unwrap();
    Trial {
        pipes,
        scene,
        scratch: scratch.clone(),
    }
    .replay(k, &data, &work, Method::List)
}

struct Trial<'a> {
    pipes: &'a Pipelines,
    scene: Scene<'a>,
    scratch: Scratch,
}

impl<'a> Trial<'a> {
    fn replay(&self, k: &'a Kernels, data: &Layout, work: &Work, method: Method) -> Replay<'a> {
        let scratch = &self.scratch;
        let scene = &self.scene;
        let r = &self.pipes.renderer;
        let gpu = &r.gpu;
        let mut replay = Replay {
            bytes: scratch.points.size() + scratch.centres.size(),
            ..default()
        };
        // At least one binding must be available even for a wholly rejected
        // view. No computation consumes this placeholder.
        let jobs = if work.jobs.is_empty() {
            r.storage(&[0; 8])
        } else {
            r.storage(bytemuck::cast_slice(&work.jobs))
        };
        let spans = r.storage(bytemuck::cast_slice(&data.spans));
        let ids = r.storage(bytemuck::cast_slice(&data.ids));
        let mask = (!work.mask.is_empty()).then(|| r.storage(bytemuck::cast_slice(&work.mask)));
        let index = usize::from(mask.is_some());
        let mut shared = vec![(5, &jobs), (8, &spans), (9, &ids)];
        if let Some(bits) = &mask {
            shared.push((10, bits));
        }
        replay.bytes += shared.iter().map(|(_, b)| b.size()).sum::<u64>();
        if work.skin > 0 {
            let poses: Vec<_> = scene.draws.iter().map(|d| d.pose).collect();
            let offsets: Vec<_> = scene
                .draws
                .iter()
                .enumerate()
                .map(|(i, d)| [count(d.points.start), scratch.starts[i]])
                .collect();
            let poses = r.storage(bytemuck::cast_slice(&poses));
            let offsets = r.storage(bytemuck::cast_slice(&offsets));
            replay.bytes += poses.size() + offsets.size();
            let mut bindings = shared.clone();
            bindings.extend([
                (2, &scratch.points),
                (4, &poses),
                (6, &offsets),
                (7, &scratch.centres),
            ]);
            let skin = &k.skin[index];
            replay.pass(SKIN, skin, bind(gpu, skin, &bindings), work.skin);
        }
        scratch.project(
            &mut replay,
            self.pipes,
            scene.draws,
            &scene.views,
            &scene.visible,
            ProjectionMode::Clusters {
                kernel: &k.project[index],
                bindings: &shared,
                ranges: &work.ranges,
                rejects: method != Method::All,
            },
        );
        replay
    }

    fn verify(
        &self,
        replay: &Replay,
        data: &Layout,
        work: &Work,
        centres: &[Vec4],
        records: &[Vec<u8>],
        name: &str,
    ) {
        let gpu = &self.pipes.renderer.gpu;
        let mut expected = vec![Vec4::ZERO; centres.len()];
        for (j, &[cluster, slot]) in work.jobs[..work.skin as usize].iter().enumerate() {
            if !work.mask.is_empty() && work.mask[j / 32] & (1 << (j % 32)) == 0 {
                continue;
            }
            let [start, n] = data.spans[cluster as usize];
            for &id in &data.ids[start as usize..(start + n) as usize] {
                let address = (self.scratch.starts[slot as usize] + id) as usize;
                expected[address] = centres[address];
            }
        }
        let mut e = gpu.0.create_command_encoder(&default());
        e.clear_buffer(&self.scratch.centres, 0, None);
        gpu.1.submit([e.finish()]);
        replay.check(gpu);
        assert_eq!(
            read::<Vec4>(gpu, &self.scratch.centres),
            expected,
            "{name} centres"
        );
        bones::compare(gpu, &self.scratch, records, name);
    }

    fn run(
        &self,
        app: &mut App,
        points: &[VoxelPoint],
        name: &str,
        kernels: &[Kernels],
        timed: bool,
    ) {
        let gpu = &self.pipes.renderer.gpu;
        let baseline = self.scene.replay(self.pipes, &self.scratch, Selection::Cpu);
        let control = self.scene.replay(self.pipes, &self.scratch, Selection::All);
        control.check(gpu);
        let centres = read::<Vec4>(gpu, &self.scratch.centres);
        let records: Vec<_> = self
            .scratch
            .records
            .iter()
            .map(|b| read_buffer(gpu, b))
            .collect();
        baseline.check(gpu);
        bones::compare(gpu, &self.scratch, &records, name);
        app.update();
        for k in kernels {
            let label = format!("{name}-{}", k.width);
            let mut runs = Vec::new();
            for spatial in [false, true] {
                let order = if spatial { "morton" } else { "source" };
                let data = Layout::new(points, self.scene.draws, k.width, spatial);
                data.report(name, order, k.width);
                let mut mask_counts = None;
                for (variant, method) in [
                    ("all", Method::All),
                    ("mask", Method::Mask),
                    ("list", Method::List),
                ] {
                    let prepare = || Work::new(&self.scene, &data, method, MAX_GROUPS);
                    let Some(work) = prepare() else {
                        // Oversized lists revert to the complete posed replay.
                        baseline.check(gpu);
                        bones::compare(gpu, &self.scratch, &records, name);
                        eprintln!("fallback,{label},{order},{variant}");
                        continue;
                    };
                    if method == Method::Mask {
                        mask_counts = Some((work.active, work.points));
                    }
                    if method == Method::List {
                        assert_eq!(mask_counts, Some((work.active, work.points)));
                    }
                    let cpu = if timed {
                        nanos(&|| {
                            std::hint::black_box(prepare());
                        })
                    } else {
                        0
                    };
                    let replay = self.replay(k, &data, &work, method);
                    self.verify(&replay, &data, &work, &centres, &records, name);
                    app.update();
                    let id = format!("{order}-{variant}");
                    let jobs = work.jobs.len();
                    let traffic = jobs * 8 + work.mask.len() * 4;
                    eprintln!(
                        "clusters,{label},{id},{cpu},{jobs},{traffic},{},{},{},{}",
                        work.active[0], work.active[1], work.points[0], work.points[1]
                    );
                    runs.push((id, replay));
                }
            }
            if timed {
                assert_eq!(runs.len(), 6);
                let control = std::slice::from_ref(&baseline);
                let mut variants = vec![("posed", control), ("repeat", control)];
                variants.extend(
                    runs.iter()
                        .map(|(id, replay)| (id.as_str(), std::slice::from_ref(replay))),
                );
                measure(app, gpu, &label, &variants);
            }
        }
    }
}

#[test]
fn cluster_sizes_and_bindings() {
    for width in WIDTHS {
        for flag in [None, Some("MASK")] {
            let module = validate(&shader(width), flag).unwrap();
            let mut skin = vec![2, 4, 5, 6, 7, 8, 9];
            let mut project = vec![0, 1, 2, 3, 5, 8, 9];
            if flag.is_some() {
                skin.push(10);
                project.push(10);
            }
            assert_eq!(kernel_bindings(&module, "skin_clusters"), skin);
            assert_eq!(kernel_bindings(&module, "project_clusters"), project);
            assert!(
                module
                    .entry_points
                    .iter()
                    .all(|e| e.workgroup_size == [count(width), 1, 1])
            );
        }
    }
}
