//! Stage 5 correctness only. Dense, independent sample surfaces make it
//! possible to compare hardware and compute before any effects hide errors.
mod contours;
mod review;

use super::super::super::coverage::Hardware;
use super::*;
use bevy::camera::CameraProjection;

const EFFECTS: &str = include_str!("surface/effects.wesl");
const SAMPLES: u32 = 4;

#[test]
fn effect_bindings_validate() {
    let staged = validate(EFFECTS, None).unwrap();
    let fused = validate(EFFECTS, Some("FUSED")).unwrap();
    assert_eq!(kernel_bindings(&staged, "collect"), [0, 1, 5, 6, 7]);
    let active = validate(EFFECTS, Some("FUSED,POINT_EFFECTS")).unwrap();
    assert_eq!(kernel_bindings(&fused, "project_fused"), [0, 2, 3, 14]);
    assert_eq!(kernel_bindings(&active, "project_fused"), [0, 2, 3, 14, 15]);
    assert_eq!(kernel_bindings(&fused, "collect_projected"), [5, 6, 7]);
    assert_eq!(kernel_bindings(&active, "collect_projected"), [5, 6, 7]);
    assert_eq!(kernel_bindings(&fused, "collect"), [0, 2, 5, 6, 7, 14]);
    assert_eq!(kernel_bindings(&staged, "pack_surface"), [0, 5, 16]);
    assert_eq!(kernel_bindings(&staged, "unpack_surface"), [0, 1, 3, 7, 16]);
    assert_eq!(kernel_bindings(&fused, "unpack_surface"), [0, 3, 7, 16]);
    // A uniform or capsule fade must not depend on centres or matrices.
    assert_eq!(kernel_bindings(&staged, "collect_static"), [0, 2, 5, 7]);
}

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

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Hit {
    depth: f32,
    rgba: u32,
    height: f32,
    distance: f32,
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

struct Camera {
    size: UVec2,
    view: Transform,
    projection: PerspectiveProjection,
}

impl Camera {
    fn new(size: UVec2, target: Vec3, offset: Vec3) -> Self {
        Self {
            size,
            view: Transform::from_translation(target + offset).looking_at(target, Vec3::Y),
            projection: PerspectiveProjection {
                near: 0.1,
                fov: 45f32.to_radians(),
                aspect_ratio: size.as_vec2().x / size.as_vec2().y,
                ..default()
            },
        }
    }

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

// Independent linear-light reference, before conversion to straight sRGB.
type Effect = [f32; 4];
const SOLID: Effect = [1., 0., 0., 0.];
const OFF: Effect = [0.; 4];
const HALF: Effect = [0.5, 0., 0., 0.];
const NEAR: Effect = [1., 0., 0., 1.];

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn shade(hit: Hit, [alpha, edge, band, near]: Effect) -> Vec4 {
    let colour = Vec4::from_array(hit.rgba.to_le_bytes().map(f32::from)) / 255.;
    let mut opacity = alpha * colour.w;
    if band > 0. {
        opacity *= smooth((edge - hit.height) / band);
    }
    if near > 0. {
        opacity *= smooth((hit.distance - 2.) / 6.);
    }
    colour.truncate().extend(1.) * opacity
}

fn compose(a: &[Hit], b: &[Hit], fx: [Effect; 2]) -> Vec<Vec4> {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .map(|(left, right)| {
            let mut sum = Vec4::ZERO;
            for (&x, &y) in left.iter().zip(right) {
                let (a, b) = (shade(x, fx[0]), shade(y, fx[1]));
                sum += if x.depth > y.depth {
                    a + b * (1. - a.w)
                } else {
                    b + a * (1. - b.w)
                };
            }
            sum * 0.25
        })
        .collect()
}
