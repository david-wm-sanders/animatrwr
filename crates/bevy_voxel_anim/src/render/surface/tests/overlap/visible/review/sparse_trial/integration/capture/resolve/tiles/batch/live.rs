//! Plan 37 4F. One offscreen view opts into the mixed pass. A separate
//! layer keeps participants out of that camera's Transparent3d phase.
//! Other cameras can still draw the same entities through Bevy.
use super::super::Layout as CloudLayout;
use super::*;
use bevy::{
    camera::visibility::RenderLayers,
    mesh::VertexAttributeValues,
    render::{Extract, ExtractSchedule, renderer::CurrentView, view::ViewTarget},
};
use std::sync::atomic::{AtomicU32, Ordering};

mod binning;
mod checks;
pub(super) mod uploads;
use binning::Pathway;
mod cost;

const TILE: u32 = 16;
const LAYER: usize = 1;

pub(super) fn shader(side: u32) -> String {
    Layout::Samples.writer(side) + "\n" + include_str!("../../../mesh_capture.wgsl")
}

#[test]
fn validate_mesh_capture() {
    let module = naga::front::wgsl::parse_str(&shader(TILE)).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
}

#[derive(Component)]
struct Participant(u32);

#[derive(Resource, Default)]
struct Geometry(Vec<Pane>);

fn eligible(m: &StandardMaterial) -> Result<(), &'static str> {
    if !m.unlit || m.alpha_mode != AlphaMode::Blend {
        return Err("expected unlit alpha blend");
    }
    if m.specular_transmission != 0. || m.diffuse_transmission != 0. || m.depth_bias != 0. {
        return Err("transmission or depth bias");
    }
    if m.base_color_texture.is_some()
        || m.emissive_texture.is_some()
        || m.normal_map_texture.is_some()
        || m.metallic_roughness_texture.is_some()
        || m.occlusion_texture.is_some()
        || m.depth_map.is_some()
    {
        return Err("textured material");
    }
    Ok(())
}

type ParticipantData = (
    &'static Participant,
    &'static Mesh3d,
    &'static MeshMaterial3d<StandardMaterial>,
    &'static GlobalTransform,
    &'static InheritedVisibility,
    &'static RenderLayers,
);

// Flatten indexed triangles once per extraction, in stable draw and primitive
// order. Read the live handles each time so edits never reuse a stale colour.
fn extract(
    mut geometry: ResMut<Geometry>,
    meshes: Extract<Res<Assets<Mesh>>>,
    materials: Extract<Res<Assets<StandardMaterial>>>,
    participants: Extract<Query<ParticipantData>>,
    route: Res<Route>,
) {
    geometry.0.clear();
    let mut draws = participants
        .iter()
        .filter(|d| d.4.get())
        .collect::<Vec<_>>();
    draws.sort_by_key(|d| d.0.0);
    assert!(draws.windows(2).all(|w| w[0].0.0 != w[1].0.0));
    for (key, mesh, material, transform, _, layers) in draws {
        assert_eq!(*layers, RenderLayers::layer(LAYER));
        let material = materials.get(&material.0).unwrap();
        if let Err(reason) = eligible(material) {
            panic!("view {:?} draw {} excluded: {reason}", route.view, key.0);
        }
        let mesh = meshes.get(&mesh.0).unwrap();
        assert_eq!(mesh.primitive_topology(), PrimitiveTopology::TriangleList);
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR));
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected float3 positions")
        };
        let indices = mesh.indices().map_or_else(
            || (0..positions.len()).collect::<Vec<_>>(),
            |i| i.iter().collect(),
        );
        let (triangles, rest) = indices.as_chunks::<3>();
        assert_eq!(rest.len(), 0, "incomplete triangle");
        let cull = match material.cull_mode {
            Some(Face::Back) => -1.,
            Some(Face::Front) => 1.,
            None => 0.,
        };
        for triangle in triangles {
            let [a, b, c] = triangle.map(|i| {
                transform
                    .transform_point(Vec3::from(positions[i]))
                    .extend(1.)
                    .to_array()
            });
            geometry.0.push(Pane {
                corners: [a, b, c, [cull, 0., 0., 0.]],
                colour: material.base_color.to_linear().to_f32_array(),
            });
        }
    }
}

#[derive(Resource)]
struct Live {
    view: Entity,
    layout: CloudLayout,
    scratch: Scratch,
    gather: ComputePipeline,
    fades: Vec<SurfaceFade>,
    grid: Grid,
    batch: Batch,
    recorded: AtomicU32,
    path: Pathway,
    uploads: Option<std::sync::Mutex<uploads::Uploads>>,
}

fn install(app: &mut App) {
    let render = app.sub_app_mut(RenderApp);
    render
        .init_resource::<Geometry>()
        .add_systems(ExtractSchedule, extract)
        .add_systems(
            bevy::render::Render,
            resize_live
                .after(bevy::render::RenderSystems::Prepare)
                .before(bevy::render::RenderSystems::Render),
        )
        .add_systems(
            Core3d,
            record_live
                .after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
        );
}

// A new image handle can precede the camera's new viewport. Wait for
// extraction to observe the actual change. The serial harness drains each
// frame including screenshot commands before the following extraction.
fn resize_live(world: &mut World) {
    let Some(live) = world.get_resource::<Live>() else {
        return;
    };
    let size = world.get::<ExtractedView>(live.view).unwrap().viewport.zw();
    if live.layout.size == size {
        return;
    }
    assert_eq!(
        live.recorded.load(Ordering::Relaxed) + 1,
        driver::attempted(world)
    );
    let live = world.remove_resource::<Live>().unwrap();
    let fades = live.fades.clone();
    eprintln!("live_resize,{:?},{size:?}", live.layout.size);
    live.retire();
    let mut replacement = Live::new(world, 0.5, size);
    replacement.fades = fades;
    world.insert_resource(replacement);
}

impl Live {
    fn retire(self) {
        let Live {
            batch,
            layout,
            scratch,
            ..
        } = self;
        let Batch {
            output,
            heads,
            nodes,
            ..
        } = batch;
        drop((heads, nodes, scratch, layout));
        drop(output);
    }

    fn new(world: &World, alpha: f32, size: UVec2) -> Self {
        let route = world.resource::<Route>();
        let view = route.view;
        let device = world.resource::<RenderDevice>();
        assert_eq!(world.get::<Msaa>(view), Some(&Msaa::Sample4));
        assert_eq!(
            world.get::<ViewTarget>(view).unwrap().main_texture_format(),
            TextureFormat::Rgba16Float
        );
        let draws = route.draws.len();
        assert!((1..=32).contains(&draws));
        assert!(size.max_element() <= 512 && size % TILE == UVec2::ZERO);
        // Reserve complete small views so moving actors never outrun their bounds.
        let limit = device.limits();
        let layout = pack_for(
            std::iter::repeat_n(URect::from_corners(UVec2::ZERO, size), draws),
            size,
            limit
                .max_buffer_size
                .min(limit.max_storage_buffer_binding_size),
            WinnerFormat::DepthOwner,
        )
        .unwrap();
        Self::allocate(world, alpha, layout)
    }

    fn allocate(world: &World, alpha: f32, mut layout: CloudLayout) -> Self {
        let view = world.resource::<Route>().view;
        let device = world.resource::<RenderDevice>();
        let draws = layout.words.len();
        let grid = Grid::new(layout.size.x, layout.size.y);
        let capacity = cost::capacity(&layout);
        let path = Pathway::selected();
        let pool = sparse::Pool::new(device, &mut layout, SIDE, capacity).unwrap();
        Self {
            view,
            scratch: Scratch::new(world, &layout, Some(pool), None),
            layout,
            gather: compact::Kernels::new(device, SIDE, Scan::Full, false).gather,
            fades: vec![SurfaceFade::Uniform(alpha); draws],
            grid,
            batch: Batch::allocate(device, grid, TILE, GeometrySource::Triangles),
            recorded: default(),
            path,
            uploads: (path == Pathway::Reuse).then(Default::default),
        }
    }
}

// Conservatively bin triangles crossing the eye into every tile. Hardware
// handles frustum clipping and the winding test with the original viewport.
fn project(
    geometry: &Geometry,
    view: &ExtractedView,
    full: bool,
    path: Pathway,
) -> (Vec<Pane>, Vec<Tile>) {
    let clip = view
        .clip_from_world
        .unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
    let size = view.viewport.zw();
    let mut panes = geometry.0.clone();
    let bounds: Vec<_> = panes
        .iter_mut()
        .map(|p| {
            let mut bounds = Rect {
                min: Vec2::splat(f32::INFINITY),
                max: Vec2::splat(f32::NEG_INFINITY),
            };
            for v in &mut p.corners[..3] {
                let pos = clip * Vec4::from(*v);
                *v = pos.to_array();
                if pos.w <= 0. {
                    bounds = Rect::from_corners(Vec2::ZERO, size.as_vec2());
                } else {
                    let pixel =
                        (pos.xy() / pos.w * Vec2::new(1., -1.) + Vec2::ONE) * 0.5 * size.as_vec2();
                    bounds.min = bounds.min.min(pixel);
                    bounds.max = bounds.max.max(pixel);
                }
            }
            bounds
        })
        .collect();
    let tiles = binning::bins(size, &bounds, full, path);
    (panes, tiles)
}

fn record_live(world: &World, mut ctx: RenderContext) {
    let Some(live) = world.get_resource::<Live>() else {
        return;
    };
    if world.resource::<CurrentView>().0 != live.view {
        return;
    }
    assert!(!world.contains_resource::<Fixed>());
    let view = world.get::<ExtractedView>(live.view).unwrap();
    assert_eq!(view.viewport.zw(), live.layout.size);
    assert_eq!(live.fades.len(), world.resource::<Route>().draws.len());
    let id = driver::attempted(world);
    assert_ne!(live.recorded.swap(id, Ordering::Relaxed), id);
    let mut clock = cost::Clock::new(world);
    let (panes, tiles) = project(world.resource(), view, live.fades.len() == 32, live.path);
    let project_ms = clock.lap();
    assert!(!panes.is_empty());
    let device = world.resource::<RenderDevice>();
    let mut cache = live.uploads.as_ref().map(|u| u.lock().unwrap());
    let geometry = uploads::upload(
        world,
        cache.as_deref_mut().map(|u| &mut u.geometry),
        BufferInitDescriptor {
            label: Some("participating Bevy triangles"),
            contents: bytemuck::cast_slice(&panes),
            usage: BufferUsages::STORAGE,
        },
    );
    let geometry_ms = clock.lap();
    let depth = world
        .get::<ViewDepthStencilTexture>(live.view)
        .unwrap()
        .texture()
        .create_view(&default());
    let frame = Frame {
        world,
        layout: &live.layout,
        scratch: &live.scratch,
        fades: &live.fades,
        audit: None,
    };
    let recorder = ctx.diagnostic_recorder();
    let diag = recorder.as_deref();
    let encoder = ctx.command_encoder();
    frame.gather_with(encoder, &live.gather, Gather::Batched, None, diag);
    let batch = &live.batch;
    // Exclude recording the common cloud gather from mesh preparation.
    clock.lap();
    let plan = batch.bind(&frame, &depth, &geometry, tiles, BASE, cache.as_deref_mut());
    drop(cache);
    let bind_ms = clock.lap();
    let span = diag.time_span(encoder, "mesh_batches");
    batch.encode(
        encoder,
        &plan,
        &live.scratch.atlas.depth.default_view,
        live.grid,
        None,
    );
    span.end(encoder);
    clock.record(project_ms, geometry_ms, bind_ms);
    let target = world.get::<ViewTarget>(live.view).unwrap();
    let group = device.create_bind_group(
        "live mixed overlay",
        &batch.blend.get_bind_group_layout(0).into(),
        &BindGroupEntries::with_indices((
            (6, &depth),
            (8, batch.output.as_entire_binding()),
            (10, plan.directory.as_entire_binding()),
        )),
    );
    let colour = target.get_color_attachment();
    assert!(colour.resolve_target.is_some());
    let span = diag.time_span(encoder, "surface_blend");
    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("mixed overlay on Bevy scene"),
        color_attachments: &[Some(colour)],
        ..default()
    });
    pass.set_pipeline(&batch.blend);
    pass.set_bind_group(0, &*group, &[]);
    pass.draw(0..3, 0..4);
    drop(pass);
    span.end(encoder);
}
