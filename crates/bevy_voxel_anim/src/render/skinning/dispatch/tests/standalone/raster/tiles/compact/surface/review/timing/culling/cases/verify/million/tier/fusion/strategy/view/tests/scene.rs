//! Check every lane before MSAA resolve. The reference is the same pose
//! without a wall. Each raw winner must survive or disappear as a unit.
use super::*;
use bevy::camera::Hdr;
use bevy::core_pipeline::Skybox;
use bevy::pbr::StandardMaterial;
use bevy::prelude::{Mesh, Mesh3d, MeshMaterial3d, Rectangle};

mod fade;
mod ghosts;
mod replay;

type Pair = [u32; 2];
const SIZE: UVec2 = UVec2::new(384, 224);
const PIXELS: usize = 384 * 224;

struct Audit {
    // Scanline order for scene depth, tile order for the two surfaces.
    scene: Vec<u32>,
    raw: Vec<Pair>,
    saved: Vec<Pair>,
    result: Vec<u32>,
}

fn state(app: &App, cam: Entity) -> (&RenderResources, &State) {
    let world = app.sub_app(RenderApp).world();
    (
        &world.resource::<Host>().pipes.renderer.gpu,
        &world.resource::<Views>().states[&render_id(app, cam)],
    )
}
pub(super) fn words<T: bytemuck::Pod>(gpu: &RenderResources, b: &Buffer) -> Vec<T> {
    bytemuck::pod_collect_to_vec(&read_buffer(gpu, b))
}

fn slot(pixel: usize, lane: usize) -> usize {
    let (x, y) = (pixel % 384, pixel / 384);
    ((y / 8 * 48 + x / 8) * 64 + y % 8 * 8 + x % 8) * 4 + lane
}

impl Audit {
    fn read(app: &App, cam: Entity) -> Self {
        assert_eq!(route(app, cam), Route::Audit);
        let (gpu, state) = state(app, cam);
        let stream = &state.runner.stream;
        let points: &[Pair] = bytemuck::cast_slice(&state.tier.case.fixture.packed);
        let a = Self {
            scene: words(gpu, &stream.live.opaque_depth),
            raw: words(gpu, stream.live.raw_winners()),
            saved: words(gpu, &stream.saved),
            result: words(gpu, state.surface.observed.as_ref().unwrap()),
        };
        assert_eq!(a.scene.len(), PIXELS * 4);
        let (mut body, mut exterior, mut interior) = (0, 0, 0);
        for p in 0..PIXELS {
            for lane in 0..4 {
                let address = slot(p, lane);
                let [z, id] = a.raw[address];
                let [depth, colour] = a.saved[address];
                let wall = a.scene[p * 4 + lane];
                let actual = a.result[p * 4 + lane];
                if id != 0 {
                    assert!(z >= wall);
                    assert_eq!(depth, z);
                    assert_ne!(colour, 0);
                    body += 1;
                    // At a fractional shell width the ink darkens the original
                    // colour. An internal contour need not be solid black.
                    let source = points[((id - 1) / 2) as usize][1];
                    if colour != source {
                        assert!(
                            colour
                                .to_le_bytes()
                                .into_iter()
                                .zip(source.to_le_bytes())
                                .all(|(a, b)| a <= b)
                        );
                        interior += 1;
                    }
                } else if colour != 0 {
                    exterior += 1;
                    assert!(depth >= wall);
                }
                let expected = if colour == 0 { wall } else { depth };
                assert_eq!(actual, expected, "depth at pixel {p}, sample {lane}");
                if state.key.single {
                    assert_eq!(a.raw[address], a.raw[slot(p, 0)]);
                    assert_eq!(a.saved[address], a.saved[slot(p, 0)]);
                }
            }
        }
        eprintln!("surfaces,{body},{interior},{exterior}");
        assert!(body > 500 && exterior > 0 && interior > 0);
        a
    }

    fn check_wall(&self, clear: &Self, single: bool) {
        let (mut kept, mut lost, mut edges) = (0, 0, 0);
        for p in 0..PIXELS {
            let mut rejected = 0;
            for lane in 0..4 {
                let i = slot(p, lane);
                let [z, id] = clear.raw[i];
                if id != 0 && z < self.scene[p * 4 + lane] {
                    assert_eq!(self.raw[i][1], 0);
                    rejected += 1;
                    lost += 1;
                } else {
                    assert_eq!(self.raw[i], clear.raw[i]);
                    kept += usize::from(id != 0);
                }
            }
            if (1..4).contains(&rejected)
                && self.scene[p * 4..p * 4 + 4]
                    .iter()
                    .any(|&d| d != self.scene[p * 4])
            {
                edges += 1;
            }
        }
        eprintln!("wall,single={single},kept={kept},lost={lost},mixed_pixels={edges}");
        assert!(kept > 500 && lost > 500);
        assert_eq!(edges == 0, single);
    }
}

pub(super) fn panel(app: &mut App, translation: Vec3, colour: Color, blend: bool) -> Entity {
    let w = app.world_mut();
    let mesh = w
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(256., 256.));
    let material = w
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: colour,
            unlit: true,
            alpha_mode: if blend {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            ..default()
        });
    w.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_translation(translation),
    ))
    .id()
}

fn skybox(app: &mut App, cam: Entity) {
    let mut image = Image::new_fill(
        wgpu::Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 6,
        },
        wgpu::TextureDimension::D2,
        &[0, 32, 96, 255],
        wgpu::TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    image.texture_view_descriptor = Some(wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..default()
    });
    let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().entity_mut(cam).insert(Skybox {
        image: Some(handle),
        brightness: 500.,
        ..default()
    });
}

// An independently compiled Bevy material or skybox can lag camera setup.
pub(super) fn ready(app: &mut App, cam: Entity, ok: impl Fn(&[u8]) -> bool) -> Vec<u8> {
    for attempt in 0..50 {
        let pixels = screenshot(app, cam);
        if attempt == 49 {
            eprintln!(
                "missing panel: corner {:?}, centre {:?}",
                &pixels[..4],
                &pixels[PIXELS * 2..PIXELS * 2 + 4]
            );
        }
        if ok(&pixels) {
            return pixels;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("missing mesh or skybox");
}

fn panels(app: &mut App, cam: Entity) -> Audit {
    let sky = ready(app, cam, |x| x[2] > 0);
    let clear = Audit::read(app, cam);
    assert!(clear.scene.iter().all(|&d| d == 0));
    panel(app, Vec3::NEG_Z * 42., Color::srgb(0., 1., 0.), false);
    let behind = ready(app, cam, |x| x[1] > 230);
    let back = Audit::read(app, cam);
    assert!(back.scene.iter().all(|&d| d > 0));
    assert!(
        back.saved.iter().eq(&clear.saved),
        "rear mesh changed the voxel layer"
    );
    let glass = panel(app, Vec3::NEG_Z * 30., Color::srgba(0., 0., 1., 0.5), true);
    let rear = ready(app, cam, |x| x[2] > 100 && x[1] < 220);
    app.world_mut()
        .get_mut::<Transform>(glass)
        .unwrap()
        .translation
        .z = 40.;
    let front = screenshot(app, cam);
    let mut checked = 0;
    for p in 0..PIXELS {
        if (0..4).all(|lane| clear.saved[slot(p, lane)][1] != 0) {
            let i = p * 4;
            assert_eq!(sky[i..i + 4], behind[i..i + 4]);
            assert_eq!(behind[i..i + 4], rear[i..i + 4]);
            if front[i..i + 4] != rear[i..i + 4] {
                checked += 1;
            }
        }
    }
    assert!(checked > 500);
    eprintln!("covered_pixels_tinted,{checked}");
    app.world_mut().despawn(glass);
    back
}

fn wall(app: &mut App, cam: Entity, single: bool) -> (Entity, Audit) {
    let clear = if single {
        app.world_mut().entity_mut(cam).insert(Msaa::Off);
        app.update();
        ready(app, cam, |x| x[1] > 230);
        Audit::read(app, cam)
    } else {
        panels(app, cam)
    };
    let rot = Quat::from_rotation_z(0.19);
    let position = rot * (Vec3::NEG_X * 128.) + Vec3::Z * 35.;
    let entity = panel(app, position, Color::srgb(1., 0., 0.), false);
    app.world_mut()
        .get_mut::<Transform>(entity)
        .unwrap()
        .rotation = rot;
    ready(app, cam, |x| x[0] > 230);
    let crossed = Audit::read(app, cam);
    crossed.check_wall(&clear, single);
    (entity, crossed)
}

fn exercise_scene(app: &mut App) {
    let root = actor(app, 0.);
    let cam = camera(app, 0, viewport(0, 0, SIZE.x, SIZE.y), Vec3::Z * 100.);
    app.world_mut().entity_mut(cam).insert((Route::Audit, Hdr));
    skybox(app, cam);
    update_until(app, |app| {
        app.world().get::<SkeletonData>(root).is_some() && route(app, cam) == Route::Audit
    });
    let (mesh, first) = wall(app, cam, false);
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(root)
        .unwrap()
        .time = 0.2;
    let early = screenshot(app, cam);
    let other = Audit::read(app, cam);
    assert!(first.scene == other.scene && first.saved != other.saved);
    replay::verify(app, cam, &first, &other);

    // The original packed route rejects the nearest result at publication.
    // Test it against per-candidate rejection with the same wall and pose.
    app.world_mut().entity_mut(cam).insert(Route::After);
    app.update();
    let late = screenshot(app, cam);
    assert_eq!(route(app, cam), Route::After);
    let (gpu, view) = state(app, cam);
    let stream = &view.runner.stream;
    assert!(
        words::<Pair>(gpu, stream.live.raw_winners())
            .iter()
            .eq(&other.raw)
    );
    assert!(words::<Pair>(gpu, &stream.saved).iter().eq(&other.saved));
    assert_eq!(blake3::hash(&late), blake3::hash(&early));
    eprintln!("early_late,{}", blake3::hash(&early));
    app.world_mut().entity_mut(cam).insert(Route::Audit);
    app.world_mut()
        .get_mut::<crate::components::AnimationPlayer>(root)
        .unwrap()
        .time = 0.;
    app.world_mut().despawn(mesh);
    let (_, single) = wall(app, cam, true);
    let edge_delta = (0..PIXELS)
        .filter(|&p| (0..4).any(|l| first.saved[slot(p, l)] != single.saved[slot(p, l)]))
        .count();
    assert!(edge_delta > 0 && edge_delta < PIXELS / 8);
    eprintln!("centre_vs_4x_changed_pixels,{edge_delta}");
}

#[test]
#[ignore = "Supervised opaque scene and winner readback"]
fn verify_bevy_scene() {
    supervised_case(exercise_scene);
}
