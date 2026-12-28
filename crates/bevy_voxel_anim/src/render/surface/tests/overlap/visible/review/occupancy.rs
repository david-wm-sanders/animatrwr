//! Untimed 3D.1 readback of the dense winner buffer. The compositor may
//! overwrite links during sorting, but it never changes the depth word.
use super::*;
use bevy::render::renderer::RenderQueue;

fn report(world: &World, label: &str, fixed: &Fixed) {
    let device = world.resource::<RenderDevice>();
    let layout = &fixed.layout;
    let winners = &fixed.scratch.winners;
    let staging = device.create_buffer(&BufferDescriptor {
        label: Some("3D.1 winner occupancy"),
        size: winners.size(),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.copy_buffer_to_buffer(winners, 0, &staging, 0, winners.size());
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    device.poll(gpu_benchmark::readback_wait()).unwrap();
    let data = staging.slice(..).get_mapped_range().unwrap();
    let samples: &[[u32; 4]] = bytemuck::cast_slice(&data);
    let hits = samples
        .iter()
        .filter(|s| s[0] != (-1_f32).to_bits())
        .count();
    assert!(hits > 0 && hits < samples.len());
    let stats = fixed.stats.get().unwrap();
    let size = layout.size;
    let output = fixed.compositor.trial.output.size();
    assert_eq!(
        Some(output),
        OutputLayout::Packed.bytes(size, &device.limits())
    );
    eprintln!(
        "view,{label},{},{},{},{},{},{},{hits},{output}",
        size.x,
        size.y,
        layout.regions.len(),
        layout.pages.len(),
        stats.dispatches,
        winners.size()
    );
    for tile in [4, 8, 16, 32] {
        let counts = audit::tiles(layout, samples, tile);
        eprintln!(
            "layers,{tile},{},{},{},{:?}",
            counts.candidates, counts.occupied, counts.clipped, counts.layers
        );
    }
}

fn measure(mut app: App, camera: Entity, label: &str, scan: Scan) {
    let adapter = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderAdapterInfo>();
    eprintln!("adapter,{}, {:?}", adapter.name, adapter.backend);
    for size in [
        UVec2::splat(SIZE),
        UVec2::splat(512),
        UVec2::new(1280, 720),
        UVec2::new(1920, 1080),
        UVec2::new(3840, 2160),
    ] {
        // A bounded smoke check can exercise all four scenes before a 4K run.
        if size.y > 512 && std::env::var_os("RWR_OCCUPANCY_PILOT").is_some() {
            break;
        }
        resize_view(&mut app, camera, size);
        // Aspect ratio changes the visible set in the partial grid.
        let mut fixed = Fixed::with_output(&app, true, OutputLayout::Packed);
        let status = app
            .world()
            .resource::<VoxelRenderStatus>()
            .view(camera)
            .unwrap();
        // The trial diverts every draw before the ordinary submission counters.
        assert_eq!(status.submitted(), 0);
        assert_eq!(fixed.draws.len(), status.expected);
        fixed.scan = scan;
        fixed.gather = Gather::Batched;
        app.sub_app_mut(RenderApp).insert_resource(fixed);
        app.update();
        let render = app.sub_app_mut(RenderApp);
        let fixed = render.world_mut().remove_resource::<Fixed>().unwrap();
        report(render.world(), label, &fixed);
    }
}

#[test]
#[ignore = "requires High, RWR_CAMERA_HDR=1, vanilla models and 4K scratch capacity"]
fn surface_tile_occupancy() {
    assert!(std::env::var_os("RWR_CAMERA_HDR").is_some());
    for grid in [Scene::Single, Scene::Full, Scene::Partial] {
        let (app, camera, _) = review_scene(Path::Trial, grid);
        let scan = if grid == Scene::Full {
            Scan::Tile16
        } else {
            Scan::Full
        };
        measure(app, camera, &format!("{grid:?}"), scan);
    }
    let (app, camera) = output::overlapping_cowboys();
    measure(app, camera, "Overlap", Scan::Full);
}
