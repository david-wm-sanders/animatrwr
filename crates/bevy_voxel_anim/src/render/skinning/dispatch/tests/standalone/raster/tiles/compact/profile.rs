//! Measure complete submissions with two timestamps. Use a separate replay
//! for phase costs so the extra timestamps don't bias the comparison.
use super::super::super::profile::{WARMUP, supervised};
use super::regions::{Regions, TwoLevel};
use super::*;
use gpu_benchmark::supervision;

const SAMPLES: u32 = 36;
// Two endpoint pairs and up to ten timestamps for the detailed replay.
const fn marks(regions: bool) -> u32 {
    if regions { 14 } else { 11 }
}

struct Trial {
    name: &'static str,
    frame: Frame,
    dense: Option<Tiled>,
    regions: Option<Regions>,
    lists: Lists,
    queries: wgpu::QuerySet,
}

fn trials(
    renderer: &mut Rasteriser,
    compact: &Compact,
    dense: &Kernels,
    grids: bool,
    two: Option<&TwoLevel>,
) -> Vec<Trial> {
    let fixtures = if grids {
        grid::frames(renderer)
    } else {
        let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
        super::super::profile::fixtures(renderer, pilot).into()
    };
    fixtures
        .into_iter()
        .map(|(name, frame)| {
            let expected = renderer.verified(&frame);
            let occupied = expected.iter().filter(|p| p.owner != 0).count();
            assert!(occupied > 0);
            eprintln!("occupied,{name},{occupied}");
            let mask = (!grids && two.is_none()).then(|| {
                let tiled = dense.prepare(renderer, &frame);
                dense.check(renderer, &frame, &tiled, &expected);
                tiled
            });
            // Fixed budgets for the whole series. Count unused IDs as allocated.
            let capacity = if grids { 1_048_576 } else { 32_768 };
            let lists = compact.prepare(renderer, &frame, capacity);
            compare(renderer, compact, &frame, &lists, &expected);
            lists.audit(&renderer.gpu, name, mask.as_ref());
            let regions = two.map(|kernels| {
                let bins = kernels.prepare(renderer, &frame, &lists, capacity);
                bins.check(renderer, kernels, &frame, &lists, &expected, name);
                bins
            });
            let queries =
                renderer
                    .gpu
                    .0
                    .wgpu_device()
                    .create_query_set(&wgpu::QuerySetDescriptor {
                        label: Some(name),
                        ty: wgpu::QueryType::Timestamp,
                        count: SAMPLES * marks(regions.is_some()),
                    });
            Trial {
                name,
                frame,
                dense: mask,
                regions,
                lists,
                queries,
            }
        })
        .collect()
}

impl Trial {
    fn control(&self, renderer: &Rasteriser, dense: &Kernels, encoder: &mut wgpu::CommandEncoder) {
        if let Some(mask) = &self.dense {
            dense.bin(encoder, &self.frame, mask);
            dense.shade(encoder, mask);
        } else {
            self.frame.clear(encoder);
            if renderer.packed.is_some() {
                renderer.dispatch(encoder, &self.frame, Phase::Packed);
            } else {
                renderer.dispatch(encoder, &self.frame, Phase::Depth);
                renderer.dispatch(encoder, &self.frame, Phase::Owner);
            }
            renderer.dispatch(encoder, &self.frame, Phase::Resolve);
        }
    }

    fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        step: u32,
        k: u32,
        renderer: &Rasteriser,
        pipelines: &Pipelines,
    ) {
        let mark = |e: &mut wgpu::CommandEncoder, j: u32| {
            if step >= WARMUP {
                e.write_timestamp(
                    &self.queries,
                    (step - WARMUP) * marks(self.regions.is_some()) + j,
                );
            }
        };
        let flat = &pipelines.flat;
        match (step + k) % 3 {
            0 => {
                mark(encoder, 0);
                if self.regions.is_some() {
                    flat.run(encoder, &self.frame, &self.lists, |_, _| {});
                } else {
                    self.control(renderer, &pipelines.dense, encoder);
                }
                mark(encoder, 1);
            }
            phase => {
                let detailed = phase == 2;
                if !detailed {
                    mark(encoder, 2);
                }
                let stamp = |e: &mut wgpu::CommandEncoder, j: u32| {
                    if detailed {
                        mark(e, 4 + j);
                    }
                };
                if let Some(regions) = &self.regions {
                    pipelines.two.as_ref().unwrap().run(
                        encoder,
                        &self.frame,
                        &self.lists,
                        regions,
                        stamp,
                    );
                } else {
                    flat.run(encoder, &self.frame, &self.lists, stamp);
                }
                if !detailed {
                    mark(encoder, 3);
                }
            }
        }
    }

    fn report(&self, gpu: &RenderResources) {
        self.lists.result(gpu).unwrap();
        let result = gpu.0.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(self.queries.count()) * 8,
            usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.0.create_command_encoder(&default());
        encoder.resolve_query_set(&self.queries, 0..self.queries.count(), &result, 0);
        gpu.1.submit([encoder.finish()]);
        let ticks = read_buffer(gpu, &result);
        let scale = f64::from(gpu.1.get_timestamp_period());
        let end = marks(self.regions.is_some()) as usize;
        for (i, chunk) in ticks.chunks_exact(end * 8).enumerate() {
            let t: Vec<_> = chunk
                .as_chunks::<8>()
                .0
                .iter()
                .copied()
                .map(u64::from_le_bytes)
                .collect();
            assert!(t[0] < t[1] && t[2] < t[3] && t[4..end].windows(2).all(|p| p[0] <= p[1]));
            let fields = [0, 2]
                .into_iter()
                .chain(4..end - 1)
                .map(|j| {
                    let ns = f64::from(u32::try_from(t[j + 1] - t[j]).unwrap()) * scale;
                    ns.to_string()
                })
                .collect::<Vec<_>>()
                .join(",");
            eprintln!("compact_ns,{},{i},{fields}", self.name);
        }
    }
}

struct Pipelines {
    flat: Compact,
    dense: Kernels,
    two: Option<TwoLevel>,
}

#[test]
#[ignore = "supervised release GPU trial, run through supervise.py"]
fn profile_flat_lists() {
    profile(false);
}

#[test]
#[ignore = "supervised release GPU trial, run through supervise.py"]
fn profile_two_levels() {
    profile(true);
}

fn profile(regions: bool) {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let grids = std::env::var_os("RWR_GRID_FRAMES").is_some();
    let mut renderer = Rasteriser::with_coverage(if grids {
        grid::axes()
    } else {
        Coverage::Billboards {
            samples: 4,
            right: Vec3::X,
            up: Vec3::Y,
        }
    });
    assert!(renderer.gpu.0.features().contains(
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
    ));
    let mut app = supervised(&renderer.gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let compact = Compact::new(&renderer);
    let dense = Kernels::new(&renderer);
    supervision::admit_timing(
        &mut app,
        if regions {
            "region-lists"
        } else {
            "compact-lists"
        },
    )
    .unwrap();
    let pipelines = Pipelines {
        two: regions.then(|| TwoLevel::new(&renderer, &compact)),
        flat: compact,
        dense,
    };
    let scenes = trials(
        &mut renderer,
        &pipelines.flat,
        &pipelines.dense,
        grids,
        pipelines.two.as_ref(),
    );
    for step in 0..WARMUP + SAMPLES {
        if step == WARMUP {
            supervision::boundary(&mut app, "before").unwrap();
        }
        for offset in 0..scenes.len() {
            let case = &scenes[(offset + step as usize) % scenes.len()];
            for k in 0..3 {
                let mut encoder = renderer.gpu.0.create_command_encoder(&default());
                case.record(&mut encoder, step, k, &renderer, &pipelines);
                renderer.gpu.1.submit([encoder.finish()]);
                app.update();
            }
        }
    }
    supervision::boundary(&mut app, "after").unwrap();
    let extra = if regions {
        "coarse_count,coarse_scan,coarse_scatter,"
    } else {
        ""
    };
    eprintln!("compact_ns,scene,frame,control,total,clear,project,{extra}count,scan,scatter,shade");
    for case in scenes {
        case.report(&renderer.gpu);
    }
}
