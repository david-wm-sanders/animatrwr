//! Stage 7D. Standalone current-frame reverse-Z rejection. Only the
//! opaque fixture supplies depth. Never feed a cloud winner back into it.
mod audit;
mod fixtures;
use super::*;

use crate::render::test_support::culling::DEPTH;
pub(super) use crate::render::test_support::culling::query;

#[derive(Clone, Copy, PartialEq)]
enum Path {
    Frustum,
    Samples,
    Fine,
    Hierarchy,
    CopyFine,
}

impl Path {
    fn early(self) -> bool {
        matches!(self, Self::Fine | Self::Hierarchy | Self::CopyFine)
    }
}

pub(super) struct DepthPipes {
    pub(super) fine: ComputePipeline,
    pub(super) coarse: ComputePipeline,
    pub(super) select: [ComputePipeline; 2],
    coverage: [ComputePipeline; 2],
}

impl DepthPipes {
    pub(super) fn new(gpu: &RenderResources) -> Self {
        let make = |entry, flag| kernel(gpu, DEPTH, entry, flag);
        Self {
            fine: make("reduce8", None),
            coarse: make("reduce32", None),
            select: [None, Some("HIERARCHY")].map(|f| make("select_draws", f)),
            coverage: [None, Some("DEPTH")].map(|f| make("covered", f)),
        }
    }
}

fn queries(scene: &Scene, v: usize) -> Vec<[u32; 6]> {
    scene
        .actors
        .iter()
        .enumerate()
        .filter(|(i, _)| scene.visible.has(v + 1, *i))
        .map(|(i, actor)| {
            let [x, y, right, bottom, nearest] = query(actor, &scene.views[v].camera);
            [x, y, right, bottom, nearest, count(i)]
        })
        .collect()
}

#[derive(Clone)]
struct Page {
    info: Buffer,
    depth: Buffer,
    fine: Buffer,
    coarse: Buffer,
    counts: Buffer,
    tests: Option<(Buffer, Vec<[u32; 6]>)>,
    size: UVec2,
}

impl Page {
    fn new(r: &Rasteriser, scene: &Scene, scratch: &Scratch, v: usize, depth: &[[u32; 4]]) -> Self {
        let size = scene.views[v].camera.size;
        assert_eq!(depth.len(), (size.x * size.y) as usize);
        let tests = queries(scene, v);
        let level = |side| {
            storage(
                &r.gpu,
                4 * u64::from(size.x.div_ceil(side) * size.y.div_ceil(side)),
            )
        };
        let info = [size.x, size.y, count(scene.visible.stride), count(v + 1)];
        Self {
            info: r.storage(bytemuck::cast_slice(&info)),
            depth: r.storage(bytemuck::cast_slice(depth)),
            fine: level(8),
            coarse: level(32),
            counts: storage(&r.gpu, scratch.records[v].size() / 6),
            tests: (!tests.is_empty()).then(|| {
                let buf = r.gpu.0.create_buffer(&BufferDescriptor {
                    label: None,
                    size: 24 * u64::from(count(tests.len())),
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (buf, tests)
            }),
            size,
        }
    }

    // Isolate the cost of a device-local staging copy. The normal
    // experiment consumes the opaque input directly.
    fn staged(&self, gpu: &RenderResources) -> Self {
        let depth = gpu.0.create_buffer(&BufferDescriptor {
            label: None,
            size: self.depth.size(),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            depth,
            ..self.clone()
        }
    }

    fn reduce<'a>(
        &self,
        replay: &mut Replay<'a>,
        gpu: &'a RenderResources,
        k: &'a DepthPipes,
        masks: &Buffer,
        path: Path,
    ) {
        let Some((tests, rects)) = &self.tests else {
            return;
        };
        let hierarchy = path == Path::Hierarchy;
        let fine = bind(
            gpu,
            &k.fine,
            &[(0, &self.info), (1, &self.depth), (2, &self.fine)],
        );
        let coarse = hierarchy.then(|| {
            bind(
                gpu,
                &k.coarse,
                &[(0, &self.info), (2, &self.fine), (3, &self.coarse)],
            )
        });
        let size = self.size;
        replay.bytes += self.fine.size() + tests.size();
        if hierarchy {
            replay.bytes += self.coarse.size();
        }
        replay.calls += 1 + u32::from(hierarchy);
        // Charge live rectangle uploads to serial latency. GPU timestamps
        // cover the submitted commands, after the queue writes.
        let updates = tests.clone();
        let rects = rects.clone();
        replay.labels.push(BIN);
        replay.steps.push(Box::new(move |e, stamp| {
            gpu.1
                .write_buffer(&updates, 0, bytemuck::cast_slice(&rects));
            let groups = |side| UVec3::new(size.x.div_ceil(side), size.y.div_ceil(side), 1);
            dispatch(e, &k.fine, &fine, groups(8));
            if let Some(group) = &coarse {
                dispatch(e, &k.coarse, group, groups(256));
            }
            stamp(e);
        }));
        let select = &k.select[usize::from(hierarchy)];
        let mut inputs = vec![(0, &self.info), (2, &self.fine), (4, tests), (5, masks)];
        if hierarchy {
            inputs.push((3, &self.coarse));
        }
        replay.pass(
            GATHER,
            select,
            bind(gpu, select, &inputs),
            u32::try_from(tests.size() / 24).unwrap().div_ceil(64),
        );
    }
}

pub(super) fn verify<'a>(
    pipes: &'a Pipelines,
    kernels: &'a DepthPipes,
    scratch: &Scratch,
    scene: Scene<'a>,
    depth: &[[u32; 4]],
) -> Replay<'a> {
    assert_eq!(scene.views.len(), 1);
    let page = Page::new(&pipes.renderer, &scene, scratch, 0, depth);
    let info = page.info.size();
    let mut replay = Trial {
        pipes,
        kernels,
        scene,
        scratch: scratch.clone(),
    }
    .prepare(&[page], Path::Hierarchy, false);
    replay.bytes += info;
    replay
}

struct Trial<'a> {
    pipes: &'a Pipelines,
    kernels: &'a DepthPipes,
    scene: Scene<'a>,
    scratch: Scratch,
}

impl<'a> Trial<'a> {
    fn replay(&self, pages: &[Page], path: Path) -> Replay<'a> {
        self.prepare(pages, path, true)
    }

    fn prepare(&self, pages: &[Page], path: Path, count_samples: bool) -> Replay<'a> {
        let gpu = &self.pipes.renderer.gpu;
        let data = &self.scratch;
        let s = &self.scene;
        let k = self.kernels;
        let mut replay = Replay {
            bytes: data.points.size() + data.centres.size(),
            ..default()
        };
        let mut staged = Vec::new();
        if path == Path::CopyFine {
            for page in pages {
                let copy = page.staged(gpu);
                let src = page.depth.clone();
                let dst = copy.depth.clone();
                replay.bytes += src.size();
                replay.labels.push(RESOLVE);
                replay.steps.push(Box::new(move |e, stamp| {
                    e.copy_buffer_to_buffer(&src, 0, &dst, 0, src.size());
                    stamp(e);
                }));
                staged.push(copy);
            }
        }
        let pages = if staged.is_empty() { pages } else { &staged };
        if path.early() {
            let masks = data.masks.clone();
            replay.bytes += masks.size();
            replay.labels.push(GATHER);
            replay.steps.push(Box::new(move |e, stamp| {
                e.clear_buffer(&masks, 0, None);
                stamp(e);
            }));
            for page in pages {
                page.reduce(&mut replay, gpu, k, &data.masks, path);
            }
        }
        // Keep 7A's CPU-visible submission list, including original slot
        // numbers. No GPU-to-CPU round trip for hidden characters.
        data.skin(&mut replay, self.pipes, s.draws, &s.visible, path.early());
        let mode = if path.early() {
            ProjectionMode::Character
        } else {
            ProjectionMode::Normal
        };
        data.project(&mut replay, self.pipes, s.draws, &s.views, &s.visible, mode);
        if !count_samples {
            return replay;
        }
        let depth = path != Path::Frustum;
        let cover = &k.coverage[usize::from(depth)];
        for (p, records) in pages.iter().zip(&data.records) {
            let mut inputs = vec![(6, records), (7, &p.counts)];
            replay.bytes += p.counts.size();
            if depth {
                inputs.extend([(0, &p.info), (1, &p.depth)]);
                replay.bytes += p.info.size() + p.depth.size();
            }
            replay.pass(
                SHADE_VIEW,
                cover,
                bind(gpu, cover, &inputs),
                u32::try_from(records.size() / RECORD)
                    .unwrap()
                    .div_ceil(128),
            );
        }
        replay
    }
}
