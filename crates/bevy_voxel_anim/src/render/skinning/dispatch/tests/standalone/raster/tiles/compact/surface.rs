//! Stage 5 correctness only. Dense, independent sample surfaces make it
//! possible to compare hardware and compute before any effects hide errors.
mod contours;
mod review;

use super::*;
use crate::render::test_support::culling::Camera;
use crate::render::test_support::raster::hardware::Hardware;
use crate::render::test_support::shader::trial::EFFECTS;
use crate::render::test_support::surface::{Effect, HALF, Hit, NEAR, OFF, SOLID, compose, shade};
use bevy::camera::CameraProjection;

const SAMPLES: u32 = 4;

fn storage(gpu: &RenderResources, bytes: u64) -> Buffer {
    gpu.0.create_buffer(&BufferDescriptor {
        label: None,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        size: bytes,
        mapped_at_creation: false,
    })
}

fn read<T: bytemuck::Pod>(gpu: &RenderResources, b: &Buffer) -> Vec<T> {
    read_buffer(gpu, b)
        .chunks_exact(size_of::<T>())
        .map(bytemuck::pod_read_unaligned)
        .collect()
}

#[derive(Clone, Copy)]
enum Pathway {
    Flat,
    Regions,
    Fused,
}

enum Collection {
    Posed,
    Bind,
    Projected(Option<[f32; 2]>),
}

impl Collection {
    fn projected([opacity, edge, band, near]: Effect) -> (Self, Effect) {
        assert_eq!(near, 0.);
        let sweep = (band > 0.).then_some([edge, band]);
        (Self::Projected(sweep), [opacity, 0., 0., 0.])
    }
}

struct Trial {
    renderer: Rasteriser,
    flat: Compact,
    alternate_projection: ComputePipeline,
    two: regions::TwoLevel,
    collect: [ComputePipeline; 2],
    collect_static: ComputePipeline,
    collect_projected: ComputePipeline,
    resolve: ComputePipeline,
}

struct Surface {
    data: Buffer,
    hits: Vec<Hit>,
    pixels: Vec<Pixel>,
}

impl Camera {
    fn frame(
        &self,
        renderer: &mut Rasteriser,
        points: &[VoxelPoint],
        draw: &Instance,
        classic: bool,
    ) -> Frame {
        renderer.coverage = Coverage::Billboards {
            samples: SAMPLES,
            right: *self.view.right(),
            up: *self.view.up(),
        };
        let mut draw = draw.clone();
        draw.outline = classic.then_some((*self.view.forward() * 2.5, 0xff00_0000));
        let clip = self.projection.get_clip_from_view() * self.view.to_matrix().inverse();
        renderer.prepare(self.size, clip, &[points], &[draw])
    }
}

impl Trial {
    fn new(renderer: Rasteriser) -> Self {
        let gpu = &renderer.gpu;
        let mut flat = Compact::new(&renderer);
        // Specialise once at setup. The staged trial uses the original
        // Stage 5 probe. Fused trials switch between plain and swept draws.
        let alternate_projection = if renderer.skin.is_none() {
            flat.0[PROJECT] = kernel(gpu, EFFECTS, "project_fused", Some("FUSED"));
            kernel(gpu, EFFECTS, "project_fused", Some("FUSED,POINT_EFFECTS"))
        } else {
            kernel(gpu, EFFECTS, "project_fused", None)
        };
        let collect_projected = kernel(gpu, EFFECTS, "collect_projected", None);
        let collect_static = kernel(gpu, EFFECTS, "collect_static", None);
        let collect = [None, Some("FUSED")].map(|feature| kernel(gpu, EFFECTS, "collect", feature));
        let resolve = kernel(gpu, EFFECTS, "resolve_pair", None);
        let two = regions::TwoLevel::new(&renderer, &flat);
        Self {
            renderer,
            flat,
            alternate_projection,
            two,
            collect,
            collect_static,
            collect_projected,
            resolve,
        }
    }

    fn surface(&self, frame: &Frame, path: Pathway) -> Surface {
        self.inspect_surface(frame, path, Collection::Posed, |_, _, _| {})
    }

    // Fold only the height curve into the colour. The remaining opacity
    // includes any character-wide capsule fade and is applied at resolve.
    fn projected_surface(&self, frame: &Frame, path: Pathway, effect: Effect) -> (Surface, Effect) {
        assert!(frame.centres.is_none());
        let (collection, uniform) = Collection::projected(effect);
        let surface = self.inspect_surface(frame, path, collection, |_, _, _| {});
        (surface, uniform)
    }

    fn inspect_surface(
        &self,
        frame: &Frame,
        path: Pathway,
        collection: Collection,
        inspect: impl FnOnce(&Lists, Option<&Lists>, &Buffer),
    ) -> Surface {
        let gpu = &self.renderer.gpu;
        let probe = matches!(path, Pathway::Fused);
        let fused = frame.centres.is_none() || probe;
        assert!(!probe || frame.centres.is_some());
        let [b] = frame.batches.as_slice() else {
            panic!("one isolated draw required")
        };
        let mut encoder = gpu.0.create_command_encoder(&default());
        let uniform;
        let mode = match collection {
            Collection::Projected(Some(sweep)) => {
                uniform = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
                    label: Some("Sweep edge and width"),
                    contents: bytemuck::bytes_of(&sweep),
                    usage: BufferUsages::UNIFORM,
                });
                PointProjection::Sweep(&self.alternate_projection, &uniform)
            }
            _ if probe => PointProjection::Probe(&self.alternate_projection),
            _ => PointProjection::Default,
        };
        let lists = self
            .flat
            .prepare_level(&self.renderer, frame, 1 << 20, None, mode);
        let n = frame.size.element_product() * SAMPLES;
        let data = storage(gpu, u64::from(n) * 16);
        let mut buffers = vec![(5, &frame.winners), (7, &data)];
        let collect = match collection {
            Collection::Projected(_) => {
                buffers.push((6, &frame.colors));
                &self.collect_projected
            }
            Collection::Bind if fused => {
                buffers.extend([(0, &b.params), (2, &b.points)]);
                &self.collect_static
            }
            _ => {
                buffers.extend([(0, &b.params), (6, &frame.colors)]);
                if fused {
                    buffers.extend([(2, &b.points), (14, &b.poses)]);
                } else {
                    buffers.push((1, frame.staged_centres()));
                }
                &self.collect[usize::from(fused)]
            }
        };
        let mut coarse = None;
        if matches!(path, Pathway::Regions) {
            let regions = self.two.prepare(&self.renderer, frame, &lists, 1 << 18);
            self.two
                .run(&mut encoder, frame, &lists, &regions, |_, _| {});
            coarse = Some(regions.bins);
        } else {
            self.flat.run(&mut encoder, frame, &lists, |_, _| {});
        }
        dispatch(
            &mut encoder,
            collect,
            &bind(gpu, collect, &buffers),
            UVec3::new(n.div_ceil(128), 1, 1),
        );
        gpu.1.submit([encoder.finish()]);
        lists.result(gpu).unwrap();
        inspect(&lists, coarse.as_ref(), &data);
        drop(coarse);
        let hits = read(gpu, &data);
        let pixels = frame.read(gpu);
        Surface { data, hits, pixels }
    }

    fn resolve(&self, a: &Surface, b: &Surface, effects: [Effect; 2]) -> Vec<Vec4> {
        let gpu = &self.renderer.gpu;
        assert_eq!(a.hits.len(), b.hits.len());
        let count = u32::try_from(a.hits.len()).unwrap() / SAMPLES;
        let out = storage(gpu, u64::from(count) * 16);
        let params = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::bytes_of(&effects),
            usage: BufferUsages::UNIFORM,
        });
        let group = bind(
            gpu,
            &self.resolve,
            &[(8, &a.data), (9, &b.data), (10, &params), (11, &out)],
        );
        let mut encoder = gpu.0.create_command_encoder(&default());
        dispatch(
            &mut encoder,
            &self.resolve,
            &group,
            UVec3::new(count.div_ceil(128), 1, 1),
        );
        gpu.1.submit([encoder.finish()]);
        let image: Vec<Vec4> = read(gpu, &out);
        let expected = compose(&a.hits, &b.hits, effects);
        for (i, (x, y)) in image.iter().zip(expected).enumerate() {
            assert!(x.abs_diff_eq(y, 2e-6), "linear pixel {i} {x:?} vs {y:?}");
        }
        image
    }
}
