//! Plan 37 5C.3. Supply the mesh compositor with the current view's native
//! compact winners. No expanded colour or depth image crosses the boundary.
use super::*;
use bevy_msaa_oit::{
    MsaaOit, MsaaOitDiagnostics, MsaaOitParticipant, MsaaOitPlugin,
    experimental::{Bindings, FragmentProvider, Gather as GatherFn, ProviderView, Standalone},
};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

mod limits;
mod live;
mod routing;
pub(super) mod status;

const SIDE: u32 = 8;

#[derive(Component)]
struct Surfaces {
    layout: Layout,
    scratch: Scratch,
    kernels: compact::Kernels,
    standalone: OnceLock<Trial>,
    mixed: AtomicBool,
    fades: Vec<SurfaceFade>,
    recorded: AtomicU32,
}

impl FragmentProvider for Surfaces {
    const BINDINGS: Bindings = Bindings {
        last: 13,
        storage: 5,
    };
    const GATHER: GatherFn = gather_inputs;
    const STANDALONE: Standalone = cloud_only;

    fn shader() -> String {
        compact::oit::input()
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
enum InputError {
    #[error("mixed composition needs at least one cloud")]
    Empty,
    #[error("mixed composition requires all clouds on one point page")]
    MultiplePages,
    #[error("the compact cloud inputs exceed device limits")]
    Capacity,
    #[error(transparent)]
    Compositor(#[from] bevy_msaa_oit::MsaaOitError),
}

fn point_page(
    world: &World,
    route: &Route,
) -> Result<AssetId<bevy::render::storage::ShaderBuffer>, InputError> {
    let mut pages = route
        .draws
        .iter()
        .map(|(draw, _)| gather::point_page(world, *draw));
    let page = pages.next().ok_or(InputError::Empty)?;
    if pages.any(|other| other != page) {
        return Err(InputError::MultiplePages);
    }
    Ok(page)
}

fn connect(app: &mut App, camera: Entity, opacity: f32) -> Result<Entity, InputError> {
    connect_with_layout(app, camera, opacity, None)
}

pub(super) fn connect_fixed(app: &mut App, camera: Entity, layout: Layout) {
    let view = connect_with_layout(app, camera, 0.5, Some(layout)).unwrap();
    let world = app.sub_app(RenderApp).world();
    let scratch = &world.get::<Surfaces>(view).unwrap().scratch;
    eprintln!("projected_winner_bytes,{}", scratch.winners.size());
}

fn connect_with_layout(
    app: &mut App,
    camera: Entity,
    opacity: f32,
    projected: Option<Layout>,
) -> Result<Entity, InputError> {
    let world = app.sub_app_mut(RenderApp).world_mut();
    let route = world.resource::<Route>();
    let view = route.view;
    let size = world.get::<ExtractedView>(view).unwrap().viewport.zw();
    point_page(world, route)?;
    let device = world.resource::<RenderDevice>();
    let limits = device.limits();
    // This camera also supports the existing cloud-only pipeline, whose
    // second point binding at index 14 needs one more slot than mixed.
    if !compact::order_fits(&limits, 1, route.draws.len()) {
        return Err(InputError::Capacity);
    }
    let mut mixed = ProviderView::new::<Surfaces>(device)?;
    let layout = if let Some(layout) = projected {
        assert_eq!(layout.size, size);
        assert_eq!(layout.words.len(), route.draws.len());
        let bounds = layout
            .regions
            .iter()
            .map(|r| r.screen)
            .reduce(|a, b| a.union(b))
            .ok_or(InputError::Empty)?;
        mixed = mixed.with_bounds(bounds);
        layout
    } else {
        moving_layout(device, size, route.draws.len())?
    };
    let (layout, scratch) = allocate(world, layout)?;
    let surfaces = Surfaces {
        layout,
        scratch,
        kernels: compact::Kernels::new(device, SIDE, Scan::Full, false),
        standalone: default(),
        mixed: default(),
        fades: vec![SurfaceFade::Uniform(opacity); route.draws.len()],
        recorded: default(),
    };
    world.entity_mut(view).insert((mixed, surfaces));
    app.world_mut()
        .entity_mut(camera)
        .insert(MsaaOit::default());
    Ok(view)
}

fn moving_layout(device: &RenderDevice, size: UVec2, clouds: usize) -> Result<Layout, InputError> {
    // Reserve full small views for moving arms.
    assert!(size.max_element() <= 512);
    let limits = device.limits();
    pack_for(
        std::iter::repeat_n(URect::from_corners(UVec2::ZERO, size), clouds),
        size,
        limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size),
        WinnerFormat::DepthOwner,
    )
    .filter(|layout| layout.fits(&limits))
    .ok_or(InputError::Capacity)
}

fn allocate(world: &World, mut layout: Layout) -> Result<(Layout, Scratch), InputError> {
    let device = world.resource::<RenderDevice>();
    let capacity = layout
        .words
        .iter()
        .map(|r| sparse::extent(*r, SIDE).element_product())
        .sum();
    let pool =
        sparse::Pool::new(device, &mut layout, SIDE, capacity).ok_or(InputError::Capacity)?;
    let scratch = Scratch::new(world, &layout, Some(pool), None);
    Ok((layout, scratch))
}

// Each route gathers the same independent winners once. Only the mixed
// path creates the extra bind group and hands samples to the mesh shader.
fn gather_surfaces<'a>(
    world: &'a World,
    view: Entity,
    encoder: &mut CommandEncoder,
    mixed: bool,
) -> (Frame<'a>, &'a Surfaces) {
    let route = world.resource::<Route>();
    assert_eq!(view, route.view);
    let surfaces = world.get::<Surfaces>(view).unwrap();
    let id = driver::attempted(world);
    assert_ne!(
        surfaces.recorded.swap(id, Ordering::Relaxed),
        id,
        "duplicate gather"
    );
    let frame = Frame {
        world,
        layout: &surfaces.layout,
        scratch: &surfaces.scratch,
        fades: &surfaces.fades,
        audit: None,
    };
    assert_eq!(route.draws.len(), surfaces.fades.len());
    surfaces.mixed.store(mixed, Ordering::Relaxed);
    frame.gather_with(
        encoder,
        &surfaces.kernels.gather,
        Gather::Batched,
        None,
        world.get_resource::<DiagnosticsRecorder>(),
    );
    (frame, surfaces)
}

fn cloud_only(world: &World, view: Entity, encoder: &mut CommandEncoder) {
    let (frame, surfaces) = gather_surfaces(world, view, encoder, false);
    let trial = surfaces.standalone.get_or_init(|| {
        let format = world.get::<ExtractedView>(view).unwrap().target_format;
        Trial::with_output(
            world.resource(),
            Some(frame.layout.size),
            format,
            OutputLayout::Packed,
        )
    });
    frame.order_compact(encoder, &trial.output, &surfaces.kernels, None);
    trial.blend(world, view, encoder);
}

pub(super) fn page_count(world: &World) -> usize {
    world
        .get::<Surfaces>(world.resource::<Route>().view)
        .unwrap()
        .layout
        .pages
        .len()
}

pub(super) fn check_fixed(app: &App, camera: Entity, mixed: bool) {
    let world = app.sub_app(RenderApp).world();
    let surfaces = world
        .get::<Surfaces>(world.resource::<Route>().view)
        .unwrap();
    assert_eq!(
        surfaces.recorded.load(Ordering::Relaxed),
        driver::completed(app)
    );
    assert_eq!(surfaces.mixed.load(Ordering::Relaxed), mixed);
    let pool = surfaces.scratch.pool.as_ref().unwrap();
    assert!((1..=pool.capacity).contains(&count(world, pool)));
    if mixed {
        assert_eq!(
            app.world()
                .resource::<MsaaOitDiagnostics>()
                .rendered(camera),
            Some(Ok(()))
        );
    }
}

fn gather_inputs(
    world: &World,
    view: Entity,
    encoder: &mut CommandEncoder,
    layout: &BindGroupLayout,
) -> BindGroup {
    let route = world.resource::<Route>();
    // A change of participants requires a fresh connection in this fixed trial.
    let page = point_page(world, route).expect("mixed point page changed after admission");
    let (frame, _) = gather_surfaces(world, view, encoder, true);
    let profile = world.get_resource::<bevy_msaa_oit::experimental::CpuProfile>();
    let started = profile.map(|_| Instant::now());
    let device = world.resource::<RenderDevice>();
    let pages = world.resource::<RenderAssets<GpuShaderBuffer>>();
    let points = &pages.get(page).unwrap().buffer;
    let (centres, _) = world.resource::<SkinningScratch>().posed_centres().unwrap();

    // Jobs describe this frame's transforms, tile offsets and fade parameters.
    // Bind the original GPU allocations for all point and sample data.
    let jobs: Vec<_> = (0..route.draws.len()).map(frame.jobs()).collect();
    let params = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("OIT cloud jobs"),
        contents: bytemuck::cast_slice(&jobs),
        usage: BufferUsages::STORAGE,
    });
    let slots = &frame.scratch.pool.as_ref().unwrap().slots;
    let inputs = device.create_bind_group(
        "OIT native winners",
        layout,
        &BindGroupEntries::with_indices((
            (2, points.as_entire_binding()),
            (3, centres.as_entire_binding()),
            (9, params.as_entire_binding()),
            (11, slots.as_entire_binding()),
            (13, frame.scratch.winners.as_entire_binding()),
        )),
    );
    if let (Some(cpu), Some(start)) = (profile, started) {
        cpu.record("cpu_jobs", start);
    }
    inputs
}

fn shot(app: &mut App, camera: Entity, view: Entity, mixed: bool) -> Vec<u8> {
    let image = screenshot(app, camera);
    let surfaces = app
        .sub_app(RenderApp)
        .world()
        .get::<Surfaces>(view)
        .unwrap();
    assert_eq!(
        surfaces.recorded.load(Ordering::Relaxed),
        driver::completed(app)
    );
    assert_eq!(surfaces.mixed.load(Ordering::Relaxed), mixed);
    image
}

fn check(app: &mut App, camera: Entity, view: Entity, expected: Vec3) -> Vec<u8> {
    let image = shot(app, camera, view, true);
    assert_eq!(
        app.world()
            .resource::<MsaaOitDiagnostics>()
            .rendered(camera),
        Some(Ok(()))
    );
    let i = 4 * (128 * 256 + 128);
    let centre = &image[i..i + 4];
    assert!(
        matches_colour(centre, expected),
        "{centre:?} expected linear {expected:?}"
    );
    image
}

fn check_hidden_interior(app: &mut App, camera: Entity, view: Entity, red: Entity) {
    // In the stationary rig the sweep leaves local Y=0 and 1 opaque and
    // hides Y>=2. The upright blue arm presents Y=1 to the centre pixel.
    app.sub_app_mut(RenderApp)
        .world_mut()
        .get_mut::<Surfaces>(view)
        .unwrap()
        .fades
        .fill(SurfaceFade::Sweep {
            progress: 0.5,
            bottom: 0.,
            top: 3.,
            width: 0.5,
            padding: 0.,
        });
    // Look along the red arm from either end. When the transparent end
    // wins, we must see blue through it, never the opaque red interior.
    let turn = std::f32::consts::FRAC_PI_2;
    for (angle, expected) in [(-turn, Vec3::X), (turn, Vec3::Z)] {
        app.world_mut()
            .entity_mut(red)
            .insert(Transform::from_xyz(0., 1., 3.).with_rotation(Quat::from_rotation_x(angle)));
        check(app, camera, view, expected);
    }
}

#[test]
#[ignore = "supervised native compact winners with a linear 4x MSAA camera"]
fn native_winners() {
    let label = supervised_case();
    assert_eq!(label, "oit-native");
    let app = limits::trial();
    let (mut app, camera, actors) = correctness::spawn_arms(app);
    supervision::admit(&mut app, &label).unwrap();
    for (actor, z) in actors.into_iter().zip([2., -2.]) {
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .z = z;
    }
    let glass = sloping_wall(&mut app, AlphaMode::Blend);
    let handle = app
        .world()
        .get::<MeshMaterial3d<StandardMaterial>>(glass)
        .unwrap()
        .0
        .clone();
    {
        let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
        let mut pane = materials.get_mut(&handle).unwrap();
        pane.cull_mode = Some(Face::Back);
        pane.base_color = Color::linear_rgba(1., 1., 1., 0.5);
    }
    let front = Transform::from_xyz(0., 1., 6.).with_scale(Vec3::splat(0.03));
    app.world_mut()
        .entity_mut(glass)
        .insert((MsaaOitParticipant, front));
    let view = connect(&mut app, camera, 0.5).unwrap();
    update_until(&mut app, |a| {
        a.world().resource::<MsaaOitDiagnostics>().rendered(camera) == Some(Ok(()))
    });
    // Stage 4F changing_scene. The hash includes edges and internal outlines.
    let colour = Vec3::new(0.75, 0.625, 0.625);
    let mixed = check(&mut app, camera, view, colour);
    let hash = blake3::hash(&mixed).to_hex();
    eprintln!("native_winners,{hash}");
    assert_eq!(
        hash.as_str(),
        "a1969f546e17edbff89f2583d513b710e12142c725979a77fe102589a80c8469"
    );

    // Repeat the control image with instanced runs before exercising
    // mixed and empty bins, overflow and recovery on this same view.
    app.sub_app_mut(RenderApp)
        .world_mut()
        .entity_mut(view)
        .insert(bevy_msaa_oit::experimental::TileBatching::instanced_runs());
    identical(&mixed, &check(&mut app, camera, view, colour));

    // The centre now lies in a tile with no mesh triangles. Both arms must
    // still contribute, and the previous tile's glass must have been cleared.
    let aside = Transform::from_xyz(1.5, 1., 6.).with_scale(Vec3::splat(0.005));
    app.world_mut().entity_mut(glass).insert(aside);
    check(&mut app, camera, view, Vec3::new(0.5, 0.25, 0.25));
    app.world_mut().entity_mut(glass).insert(front);
    for (alpha, expected) in [(0., Vec3::new(0.5, 1., 0.5)), (0.5, colour)] {
        app.sub_app_mut(RenderApp)
            .world_mut()
            .get_mut::<Surfaces>(view)
            .unwrap()
            .fades
            .fill(SurfaceFade::Uniform(alpha));
        let image = check(&mut app, camera, view, expected);
        if alpha > 0. {
            identical(&mixed, &image);
        }
    }
    routing::verify(&mut app, camera, view, glass, front, &mixed);
    app.world_mut().entity_mut(glass).insert(aside);
    check_hidden_interior(&mut app, camera, view, actors[0]);
    driver::summary(&mut app, &label).unwrap();
}
