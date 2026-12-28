mod occlusion;
mod resident;
mod scene;
use super::*;
use crate::{
    VoxelRenderStatus,
    render::test_support::{
        camera::{render_id, viewport},
        scene::spawn_actor,
        screenshot, supervised_device, target, update_until,
    },
};
use bevy::{
    camera::{Viewport, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    prelude::Camera as BevyCamera,
};

fn camera(app: &mut App, order: isize, rect: Viewport, position: Vec3) -> Entity {
    camera_on(app, order, rect, position, UVec2::new(384, 224))
}

// Only the experimental host reads Route.
fn camera_on(app: &mut App, order: isize, rect: Viewport, position: Vec3, size: UVec2) -> Entity {
    let entity = crate::render::test_support::camera::camera_on(app, order, rect, position, size);
    app.world_mut().entity_mut(entity).insert(Route::After);
    entity
}

fn actor(app: &mut App, time: f32) -> Entity {
    let host = app.sub_app(RenderApp).world().resource::<Host>();
    let model = host.model.clone();
    actor_with(app, model, time)
}

fn actor_with(app: &mut App, model: VoxelModelAsset, time: f32) -> Entity {
    let clip = app
        .sub_app(RenderApp)
        .world()
        .resource::<Host>()
        .clip
        .clone();
    spawn_actor(app, model, clip, time)
}

fn route(app: &App, cam: Entity) -> Route {
    app.sub_app(RenderApp).world().resource::<Views>().routes[&render_id(app, cam)]
}

fn read(app: &mut App, cam: Entity, expected: Route, empty: bool) -> Vec<u8> {
    let pixels = screenshot(app, cam);
    assert_eq!(route(app, cam), expected);
    let world = app.sub_app(RenderApp).world();
    let frame = world.get::<Frame>(render_id(app, cam));
    let fallback = matches!(expected, Route::Billboards(_));
    assert_eq!(frame.is_none(), fallback);
    if let Some(f) = frame {
        assert!(f.commands.lock().unwrap().is_none());
    }
    if !empty {
        let report = app
            .world()
            .resource::<VoxelRenderStatus>()
            .view(cam)
            .unwrap();
        assert_eq!(report.submitted(), usize::from(fallback));
    }
    let rect = app
        .world()
        .get::<BevyCamera>(cam)
        .unwrap()
        .viewport
        .as_ref()
        .unwrap();
    let width = app
        .world()
        .get::<BevyCamera>(cam)
        .unwrap()
        .physical_target_size()
        .unwrap()
        .x;
    let mut coloured = 0;
    for (index, pixel) in (0u32..).zip(pixels.as_chunks::<4>().0.iter()) {
        if pixel[..3] != [0, 0, 0] {
            let pos = UVec2::new(index % width, index / width);
            assert!(
                pos.cmpge(rect.physical_position).all()
                    && pos.cmplt(rect.physical_position + rect.physical_size).all(),
                "outside viewport {pos:?}: {pixel:?}"
            );
            coloured += 1;
        }
    }
    eprintln!("view,{cam:?},{expected:?},{coloured} coloured pixels");
    if empty {
        assert_eq!(coloured, 0);
    } else {
        assert!(coloured > 500);
    }
    pixels
}

fn exercise(app: &mut App) {
    // Bevy clears the final target outside the viewport with the global
    // clear colour, independently of the camera's internal clear.
    app.insert_resource(ClearColor(Color::BLACK));
    let first = actor(app, 0.);
    let a = camera(app, 0, viewport(16, 8, 320, 180), Vec3::Z * 100.);
    let off = Route::Billboards("disabled");
    app.world_mut().entity_mut(a).insert(off);
    update_until(app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(a)
            .is_some_and(|r| r.submitted() == 1)
    });
    let fallback = read(app, a, off, false);
    app.world_mut().entity_mut(a).insert(Route::After);
    app.update();
    assert_eq!(route(app, a), Route::Billboards("warming view"));
    let baseline = read(app, a, Route::After, false);
    assert!(baseline != fallback);
    app.world_mut().entity_mut(a).insert(Route::Before);
    assert!(
        read(app, a, Route::Before, false) == baseline,
        "opaque control differs"
    );
    app.world_mut().entity_mut(a).insert(Route::After);
    let draw = app
        .world()
        .get::<Children>(first)
        .unwrap()
        .iter()
        .find(|id| app.world().get::<BillboardDraw>(*id).is_some())
        .unwrap();
    for id in [draw, a] {
        app.world_mut()
            .entity_mut(id)
            .insert(RenderLayers::layer(1));
    }
    let second = actor(app, 0.2);
    let b = camera(app, 1, viewport(60, 24, 240, 172), Vec3::new(70., 20., 60.));
    // Exercise the viewer's linear colour target alongside the sRGB control.
    app.world_mut().entity_mut(b).insert((
        bevy::camera::Hdr,
        bevy::core_pipeline::tonemapping::DebandDither::Disabled,
    ));
    update_until(app, |app| app.world().get::<SkeletonData>(second).is_some());
    let other = read(app, b, Route::After, false);
    assert!(other != baseline);
    assert!(read(app, a, Route::After, false) == baseline);
    app.world_mut().entity_mut(b).insert(Route::Before);
    assert!(read(app, b, Route::Before, false) == other);
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(second)
        .unwrap()
        .time = 0.05;
    let moved = read(app, b, Route::Before, false);
    assert!(moved != other, "the live pose must update the winners");
    app.world_mut().entity_mut(b).insert(Route::After);
    assert!(read(app, b, Route::After, false) == moved);
    assert!(read(app, a, Route::After, false) == baseline);
    app.world_mut().entity_mut(b).insert(RenderLayers::layer(7));
    app.update();
    let empty = route(app, b);
    assert!(matches!(empty, Route::Billboards(_)));
    read(app, b, empty, true);
    let old = render_id(app, b);
    app.world_mut().despawn(b);
    app.world_mut().get_mut::<BevyCamera>(a).unwrap().viewport = Some(viewport(32, 20, 281, 157));
    app.update();
    assert_eq!(route(app, a), Route::Billboards("warming view"));
    assert!(
        !app.sub_app(RenderApp)
            .world()
            .resource::<Views>()
            .states
            .contains_key(&old)
    );
    let resized = read(app, a, Route::After, false);
    assert!(resized != baseline);
    check_fallback(app, a, off, &resized);
}

fn check_fallback(app: &mut App, a: Entity, off: Route, resized: &[u8]) {
    // Only the late route needs a sampleable depth texture.
    let usage = app.world().get::<Camera3d>(a).unwrap().depth_texture_usages;
    app.world_mut()
        .get_mut::<Camera3d>(a)
        .unwrap()
        .depth_texture_usages = wgpu::TextureUsages::RENDER_ATTACHMENT.into();
    let unavailable = read(app, a, Route::Billboards("depth is not sampleable"), false);
    app.world_mut().entity_mut(a).insert(Route::Before);
    assert!(read(app, a, Route::Before, false) == resized);
    app.world_mut()
        .get_mut::<Camera3d>(a)
        .unwrap()
        .depth_texture_usages = usage;
    app.world_mut()
        .entity_mut(a)
        .insert((Route::After, Msaa::Off));
    update_until(app, |app| {
        app.world()
            .resource::<VoxelRenderStatus>()
            .view(a)
            .is_some_and(|r| r.submitted() == 1)
    });
    read(app, a, Route::Billboards("requires 4x MSAA"), false);
    app.world_mut().entity_mut(a).insert(Msaa::Sample4);
    assert!(read(app, a, Route::After, false) == resized);
    app.world_mut().entity_mut(a).insert(off);
    assert!(read(app, a, off, false) == unavailable);
}

#[test]
#[ignore = "Requires the supervised GPU harness and vanilla assets"]
fn verify_bevy_view() {
    supervised_case(exercise);
}
fn supervised_case(run: fn(&mut App)) {
    configured_case(|_| {}, run);
}
fn configured_case(configure: fn(&mut App), run: fn(&mut App)) {
    supervised_device(
        |app, gpu| {
            configure(app);
            install_host(app, gpu);
        },
        run,
    );
}

fn install_host(app: &mut App, gpu: RenderResources) {
    let renderer = Rasteriser::on_device(grid::axes(), false, gpu);
    let (model, clip) = running_cowboy();
    install(
        app,
        Host {
            bounds: BoneBounds::new(&model.points),
            translucent: model.points.iter().any(|p| p.color.alpha < 1.0),
            pipes: Pipelines::new(renderer),
            model,
            clip,
        },
    );
}
