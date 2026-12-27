//! Compare the same physical viewport on a full and a padded target.
//! One supervised process per size, colour format and origin.
use super::*;
#[cfg(feature = "compute-rasterisation")]
mod plugin;
use crate::point_pool::tests::read_range;

struct Shot {
    cam: Entity,
    size: UVec2,
    origin: UVec2,
    stride: usize,
    hdr: bool,
}

impl Shot {
    fn new(app: &mut App) -> Self {
        let width: u32 = std::env::var("RWR_VIEW_WIDTH").unwrap().parse().unwrap();
        assert!(matches!(width, 320 | 1920 | 2560 | 3840));
        let size = UVec2::new(width, width * 9 / 16);
        let offset = std::env::var_os("RWR_VIEW_OFFSET").is_some();
        let origin = if offset {
            UVec2::new(16, 8)
        } else {
            UVec2::ZERO
        };
        // Keep the SDR readback row aligned to 256 bytes.
        let backing = if offset {
            size + UVec2::new(64, 16)
        } else {
            size
        };
        let cam = camera_on(
            app,
            0,
            viewport(origin.x, origin.y, width, size.y),
            Vec3::Z * 100.,
            backing,
        );
        let hdr = std::env::var_os("RWR_VIEW_HDR").is_some();
        if hdr {
            app.world_mut().entity_mut(cam).insert((
                bevy::camera::Hdr,
                bevy::core_pipeline::tonemapping::DebandDither::Disabled,
            ));
        }
        app.world_mut().entity_mut(cam).insert(Route::Before);
        Self {
            cam,
            size,
            origin,
            stride: backing.x as usize,
            hdr,
        }
    }

    fn first(&self) -> usize {
        (self.origin.y as usize * self.stride + self.origin.x as usize) * 4
    }

    fn crop(&self, pixels: &[u8], label: &str) -> Vec<u8> {
        let mut crop = Vec::with_capacity(self.size.element_product() as usize * 4);
        for y in 0..self.size.y as usize {
            let start = self.first() + y * self.stride * 4;
            crop.extend_from_slice(&pixels[start..start + self.size.x as usize * 4]);
        }
        eprintln!(
            "viewport,{},{},{},{label},{}",
            self.size.x,
            self.hdr,
            self.origin.x,
            blake3::hash(&crop)
        );
        crop
    }

    // Read in multiples of 8 rows so each strip contains complete tiles.
    // At 4K, a staging buffer for 128 rows is 15 MiB.
    // Green is behind the actor. The 50% red pane moves from behind to in
    // front. Resolve the four linear samples, then compare the final SDR bytes.
    fn inspect(&self, app: &App, images: [&[u8]; 4]) {
        let world = app.sub_app(RenderApp).world();
        let gpu = &world.resource::<Host>().pipes.renderer.gpu;
        let state = &world.resource::<Views>().states[&render_id(app, self.cam)];
        assert_eq!(
            state.key.format == wgpu::TextureFormat::Rgba16Float,
            self.hdr
        );
        let stream = &state.runner.stream;
        let refs = stream.live.validate(gpu);
        let width = self.size.x as usize;
        let mut counts = [0usize; 4];
        let mut check = ColourCheck::default();
        let mut owners = blake3::Hasher::new();
        let mut colours = blake3::Hasher::new();
        let height = self.size.y as usize;
        for y0 in (0..height).step_by(128) {
            let rows = (height - y0).min(128);
            let strip = |buffer: &Buffer| {
                let row_bytes = u64::from(self.size.x) * 32;
                read_range(
                    gpu,
                    buffer,
                    row_bytes * y0 as u64,
                    row_bytes * rows.next_multiple_of(8) as u64,
                )
            };
            let raw = strip(stream.live.raw_winners());
            let saved = strip(&stream.saved);
            owners.update(&raw);
            colours.update(&saved);
            for y in 0..rows {
                for x in 0..width {
                    let mut sums = [Vec4::ZERO; 4];
                    for lane in 0..4 {
                        let tile = (y / 8) * (width / 8) + x / 8;
                        let i = ((tile * 64 + y % 8 * 8 + x % 8) * 4 + lane) * 8;
                        let lane_word =
                            |b: &[u8], j| u32::from_le_bytes(b[j..j + 4].try_into().unwrap());
                        let owner = lane_word(&raw, i + 4);
                        let paint = lane_word(&saved, i + 4);
                        let rgba = if paint == 0 {
                            assert_eq!(owner, 0);
                            counts[0] += 1;
                            Vec4::new(0., 1., 0., 1.)
                        } else {
                            if owner == 0 {
                                counts[1] += 1;
                            } else {
                                assert_eq!(lane_word(&raw, i), lane_word(&saved, i));
                                let index = ((owner - 1) / 2) as usize;
                                let packed: &[[u32; 2]] =
                                    bytemuck::cast_slice(&state.tier.case.fixture.packed);
                                counts[if paint == packed[index][1] { 2 } else { 3 }] += 1;
                            }
                            // Fractional exterior ink still writes depth. Keep
                            // its alpha through the glass blend and resolve.
                            Vec4::from_array(paint.to_le_bytes().map(f32::from)) / 255.
                        };
                        let tinted = (rgba + Vec4::new(1., 0., 0., 1.)) * 0.5;
                        sums[0] += if paint == 0 { Vec4::W } else { rgba };
                        sums[1] += rgba;
                        sums[2] += if paint == 0 { tinted } else { rgba };
                        sums[3] += tinted;
                    }
                    let j = ((y0 + y) * width + x) * 4;
                    for (pass, sum) in sums.into_iter().enumerate() {
                        let v = sum * 0.25;
                        let expected =
                            Srgba::from(LinearRgba::new(v.x, v.y, v.z, v.w)).to_u8_array();
                        let got: [u8; 4] = images[pass][j..j + 4].try_into().unwrap();
                        check.pixel(pass, x, y0 + y, expected, got);
                    }
                }
            }
        }
        eprintln!("winners,{},{}", owners.finalize(), colours.finalize());
        eprintln!("strips,refs={refs},background_exterior_body_interior={counts:?},{check:?}");
        assert!(counts.into_iter().all(|n| n > 0));
        // Preserve Plan 35's DX12 sRGB foreground glass failure as a diagnostic.
        assert_eq!(check.errors[..3], [0; 3]);
        if self.hdr || gpu.2.backend != wgpu::Backend::Dx12 {
            assert_eq!(check.errors[3], 0);
        }
    }
}

#[derive(Debug, Default)]
struct ColourCheck {
    errors: [usize; 4],
    maximum: [u8; 4],
}

impl ColourCheck {
    fn pixel(&mut self, pass: usize, x: usize, y: usize, expected: [u8; 4], got: [u8; 4]) {
        let delta = got
            .iter()
            .zip(expected)
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        self.maximum[pass] = self.maximum[pass].max(delta);
        if delta > 2 {
            if self.errors[pass] == 0 {
                eprintln!("pixel,{pass},{x},{y},{expected:?},{got:?}");
            }
            self.errors[pass] += 1;
        }
    }
}

fn exercise(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK));
    let root = actor(app, 0.);
    let shot = Shot::new(app);
    let cam = shot.cam;
    update_until(app, |app| {
        app.world().get::<SkeletonData>(root).is_some() && route(app, cam) == Route::Before
    });
    let reference = read(app, cam, Route::Before, false);
    app.world_mut().entity_mut(cam).insert(Route::Resident);
    let clean = resident(app, cam);
    assert!(reference == clean, "early and late opaque routes differ");
    let clean = shot.crop(&clean, "clean");
    failures::inspect(app, cam, Route::Resident);

    let first = shot.first();
    scene::panel(app, Vec3::NEG_Z * 42., Color::srgb(0., 1., 0.), false);
    let green = shot.crop(&scene::ready(app, cam, |p| p[first + 1] > 230), "opaque");
    let pane = scene::panel(
        app,
        Vec3::NEG_Z * 30.,
        Color::linear_rgba(1., 0., 0., 0.5),
        true,
    );
    let rear = shot.crop(
        &scene::ready(app, cam, |p| p[first] > 100 && p[first + 1] < 220),
        "rear",
    );
    app.world_mut()
        .get_mut::<Transform>(pane)
        .unwrap()
        .translation
        .z = 40.;
    let front = shot.crop(&read(app, cam, Route::Resident, false), "front");
    assert!(front != rear);
    failures::inspect(app, cam, Route::Resident);
    shot.inspect(app, [&clean, &green, &rear, &front]);
}

#[test]
#[ignore = "Supervise each RWR_VIEW_WIDTH, RWR_VIEW_HDR and RWR_VIEW_OFFSET case separately"]
fn verify_bevy_resolution() {
    resident_case(exercise);
}
