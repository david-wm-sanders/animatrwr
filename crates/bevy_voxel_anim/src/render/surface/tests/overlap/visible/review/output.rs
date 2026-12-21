//! Compare the 3B control and compact output against a fully instrumented
//! scan, including linear samples before the camera blend and MSAA resolve.
use super::*;
use bevy::render::renderer::RenderQueue;

#[test]
fn output_layout_checks_four_samples_and_device_limits() {
    let view = UVec2::splat(512);
    let mut limits = WgpuLimits::default();
    let compact = 16 * 1024 * 1024;
    assert_eq!(size_of::<Lane>(), 32);
    for layout in [OutputLayout::Audit, OutputLayout::Padded] {
        assert_eq!(layout.bytes(view, &limits), Some(2 * compact));
    }
    limits.max_storage_buffer_binding_size = compact;
    assert_eq!(OutputLayout::Compact.bytes(view, &limits), Some(compact));
    assert_eq!(OutputLayout::Packed.bytes(view, &limits), Some(compact / 2));
    assert_eq!(OutputLayout::Padded.bytes(view, &limits), None);
    limits.max_buffer_size = compact - 1;
    assert_eq!(OutputLayout::Compact.bytes(view, &limits), None);
    assert_eq!(
        OutputLayout::Compact.bytes(UVec2::splat(u32::MAX), &limits),
        None
    );
    assert_eq!(OutputLayout::Compact.bytes(UVec2::ZERO, &limits), None);
}

fn read_samples(world: &World, layout: OutputLayout, blocked: bool) -> Vec<[u32; 4]> {
    let device = world.resource::<RenderDevice>();
    let fixed = world.resource::<Fixed>();
    let buffer = &fixed.compositor.trial.output;
    let size = fixed.layout.size;
    let view = world.resource::<Route>().view;
    let format = world
        .get::<bevy::render::view::ViewTarget>(view)
        .unwrap()
        .main_texture_format();
    assert_eq!(
        format == TextureFormat::Rgba16Float,
        std::env::var_os("RWR_CAMERA_HDR").is_some()
    );
    eprintln!(
        "{format:?} {layout:?} {size:?} output {} B, binding limit {} B",
        buffer.size(),
        device.limits().max_storage_buffer_binding_size
    );
    assert_eq!(Some(buffer.size()), layout.bytes(size, &device.limits()));
    let staging = device.create_buffer(&BufferDescriptor {
        label: Some("3C sample comparison"),
        size: buffer.size(),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
    device.poll(gpu_benchmark::readback_wait()).unwrap();
    let data = staging.slice(..).get_mapped_range().unwrap();
    if layout == OutputLayout::Packed {
        let halves: &[[u16; 4]] = bytemuck::cast_slice(&data);
        return halves
            .iter()
            .map(|sample| sample.map(|v| half::f16::from_bits(v).to_f32().to_bits()))
            .collect();
    }
    let words: &[[u32; 4]] = bytemuck::cast_slice(&data);
    if layout == OutputLayout::Audit {
        // The foreground panel must hide some otherwise valid winners.
        if blocked {
            assert!(words.chunks_exact(2).any(|lane| lane[0][0] > lane[0][1]));
        }
        assert!(words.chunks_exact(2).any(|lane| lane[0][1] > 0));
    }
    let samples: Vec<_> = words
        .chunks_exact(layout.full_precision_vectors() as usize)
        .map(|lane| *lane.last().unwrap())
        .collect();
    assert_eq!(samples.len(), (size.x * size.y * 4) as usize);
    for i in 0..4 {
        assert!(samples.chunks_exact(4).any(|pixel| pixel[i][3] != 0));
    }
    assert!(
        samples
            .chunks_exact(4)
            .any(|pixel| pixel.iter().any(|s| s[3] != pixel[0][3]))
    );
    samples
}

fn capture(
    app: &mut App,
    camera: Entity,
    fixed: Fixed,
    layout: OutputLayout,
    blocked: bool,
) -> (Vec<u8>, Vec<[u32; 4]>) {
    app.sub_app_mut(RenderApp).insert_resource(fixed);
    let image = screenshot(app, camera);
    let render = app.sub_app_mut(RenderApp);
    let samples = read_samples(render.world(), layout, blocked);
    render.world_mut().remove_resource::<Fixed>();
    (image, samples)
}

fn compare(app: &mut App, camera: Entity, scan: Scan, blocked: bool) -> usize {
    let mut render = |layout| {
        let mut fixed = Fixed::with_output(app, true, layout);
        fixed.gather = Gather::Batched;
        fixed.scan = scan;
        capture(app, camera, fixed, layout, blocked)
    };
    let (reference, samples) = render(OutputLayout::Audit);
    if blocked {
        assert!(reference.chunks_exact(4).any(|p| p[3] == 0));
        assert!(reference.chunks_exact(4).any(|p| (1..255).contains(&p[3])));
        assert!(reference.chunks_exact(4).any(|p| p[3] == 255));
    }
    let mut mismatches = 0;
    for layout in [OutputLayout::Padded, OutputLayout::Compact] {
        let (image, actual) = render(layout);
        identical(
            bytemuck::cast_slice(&samples),
            bytemuck::cast_slice(&actual),
        );
        // Check every layout's samples even if the native sRGB resolve
        // differs. The final assertion still requires exact byte equality.
        assert_eq!(reference.len(), image.len());
        if let Some(i) = reference.iter().zip(&image).position(|(a, b)| a != b) {
            let delta = reference
                .iter()
                .zip(&image)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            eprintln!(
                "{layout:?} identical linear samples, resolved byte {i}: {} vs {}, max delta {delta}",
                reference[i], image[i]
            );
            mismatches += 1;
        }
    }
    mismatches
}

#[test]
#[ignore = "requires High with 4x MSAA and installed vanilla models"]
fn compact_samples_match_audit_before_and_after_blend() {
    let mut mismatches = 0;
    for grid in [Scene::Single, Scene::Full, Scene::Partial] {
        let (mut app, camera, _) = scene(Path::Trial, false, grid);
        let blocked = grid == Scene::Single;
        if blocked {
            app.world_mut()
                .get_mut::<Camera>(camera)
                .unwrap()
                .clear_color = ClearColorConfig::Custom(Color::NONE);
            camera_colour::panel(&mut app, Color::linear_rgb(0., 0., 1.), 40., 0., 5., 0.12);
        }
        for side in [SIZE, 512] {
            resize(&mut app, camera, side);
            mismatches += compare(
                &mut app,
                camera,
                if grid == Scene::Full {
                    Scan::Tile16
                } else {
                    Scan::Full
                },
                blocked,
            );
        }
    }
    assert_eq!(mismatches, 0, "resolved images differing from audit");
}

// Measure the deliberate rounding independently of the strict audit above.
// Half conversion on the GPU may choose the other adjacent representable
// value. Require a bracketing half, and exact zeroes and ones.
#[expect(
    clippy::float_cmp,
    reason = "Check exact representability and rounding to binary16 neighbours"
)]
pub(super) fn inspect_packing(reference: &[[u32; 4]], packed: &[[u32; 4]]) {
    assert_eq!(reference.len(), packed.len());
    let mut peak = [0.0_f32; 4];
    let mut endpoints = [0_usize; 2];
    let mut rounded = 0;
    for (full, stored) in reference.iter().zip(packed) {
        for i in 0..4 {
            let x = f32::from_bits(full[i]);
            let y = f32::from_bits(stored[i]);
            assert!(x.is_finite() && x >= 0.);
            if x == y {
                continue;
            }
            let nearest = half::f16::from_f32(x);
            let h = nearest.to_f32();
            let adjacent = nearest
                .to_bits()
                .checked_add_signed(if x > h { 1 } else { -1 });
            assert_ne!(x, h);
            assert!(y == h || adjacent.is_some_and(|v| half::f16::from_bits(v).to_f32() == y));
            rounded += 1;
            peak[i] = peak[i].max((x - y).abs());
            if i == 3 {
                endpoints[0] += usize::from(y == 0.);
                endpoints[1] += usize::from(y == 1.);
            }
        }
    }
    eprintln!(
        "rounded components {rounded}, max linear delta {peak:?}, alpha rounded to zero/one {endpoints:?}"
    );
}

fn compare_packed(app: &mut App, camera: Entity, label: &str, scan: Scan, fades: &[SurfaceFade]) {
    let mut render = |layout| {
        let mut fixed = Fixed::with_output(app, true, layout);
        fixed.gather = Gather::Batched;
        fixed.scan = scan;
        if !fades.is_empty() {
            fixed.fades.copy_from_slice(fades);
        }
        capture(app, camera, fixed, layout, false)
    };
    let (reference, samples) = render(OutputLayout::Compact);
    let (actual, packed) = render(OutputLayout::Packed);
    if label == "faint" {
        // At least one sample must contain both translucent surfaces.
        assert!(samples.iter().any(|s| f32::from_bits(s[3]) > 0.00015));
    }
    inspect_packing(&samples, &packed);
    assert_eq!(reference.len(), actual.len());
    let mut peak = [0_u8; 4];
    let mut changed = 0;
    for (a, b) in reference.chunks_exact(4).zip(actual.chunks_exact(4)) {
        changed += usize::from(a != b);
        for i in 0..4 {
            peak[i] = peak[i].max(a[i].abs_diff(b[i]));
        }
    }
    eprintln!(
        "packed {label} changed pixels {changed}/{} max byte delta {peak:?}",
        actual.len() / 4
    );
    if let Some(dir) = std::env::var_os("RWR_PACKED_REVIEW") {
        for (suffix, data) in [("compact", reference), ("packed", actual)] {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{label}-{suffix}.rgba")),
                data,
            )
            .unwrap();
        }
    }
}

#[test]
#[ignore = "requires High with 4x MSAA, RWR_CAMERA_HDR=1 and installed vanilla models"]
fn packed_overlay_precision() {
    assert!(std::env::var_os("RWR_CAMERA_HDR").is_some());
    for grid in [Scene::Single, Scene::Partial, Scene::Full] {
        let (mut app, camera, _) = scene(Path::Trial, false, grid);
        let scan = if grid == Scene::Full {
            Scan::Tile16
        } else {
            Scan::Full
        };
        if grid == Scene::Single {
            app.world_mut()
                .get_mut::<Camera>(camera)
                .unwrap()
                .clear_color = ClearColorConfig::Custom(Color::NONE);
            camera_colour::panel(&mut app, Color::linear_rgb(0., 0., 1.), 40., 0., 5., 0.12);
        }
        for side in [SIZE, 512] {
            resize(&mut app, camera, side);
            compare_packed(&mut app, camera, &format!("{grid:?}-{side}"), scan, &[]);
        }
    }

    // Two overlapping clouds against saturated green reveal colour fringes.
    let (mut app, camera) = overlapping_cowboys();
    resize(&mut app, camera, 512);
    let sweep = SurfaceFade::Sweep {
        progress: 0.5,
        bottom: 0.,
        top: 60.,
        width: 48.,
        padding: 0.,
    };
    for (label, fades) in [
        ("crossing", [sweep, SurfaceFade::Uniform(0.37)]),
        ("faint", [SurfaceFade::Uniform(0.0001); 2]),
        (
            "nearly-solid",
            [SurfaceFade::Uniform(1.0_f32.next_down()); 2],
        ),
        ("opaque", [SurfaceFade::Uniform(1.0); 2]),
    ] {
        compare_packed(&mut app, camera, label, Scan::Full, &fades);
    }
}

pub(super) fn overlapping_cowboys() -> (App, Entity) {
    let mut app = setup(Path::Trial, false);
    let camera = camera(&mut app, Transform::from_xyz(0., 28., 100.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    single(&mut app);
    let rear = single(&mut app);
    app.world_mut()
        .get_mut::<crate::components::PendingVoxelCharacter>(rear)
        .unwrap()
        .transform
        .translation = Vec3::new(6., 0., -8.);
    ready(&mut app, Path::Trial, camera, 2);
    (app, camera)
}
