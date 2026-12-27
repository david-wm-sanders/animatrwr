//! Two independent hardware rasters and a CPU reference for 7C.7D.
//! Each view sees one instance and the same green wall. Only the private
//! owner/depth pairs and opaque scene depth feed the reference.
mod atlas;
mod compute;
mod visible;
use super::{
    composite::scene_depth,
    headless, owners,
    readback::{Sample, samples},
    surfaces, target, update_until,
};
use crate::VoxelSurfaceOpacity;
use bevy::{
    camera::visibility::RenderLayers,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::{
        RenderApp, render_resource::TextureUsages, renderer::RenderAdapterInfo,
        sync_world::RenderEntity,
    },
};
use bevy_rwr_assets::{VoxelAnimationAsset, VoxelModelAsset};
pub(crate) use visible::admission;

const SIZE: u32 = 256;
const CENTRE: usize = 128 * 256 + 128;

// Reverse Z. At equal depth the later instance wins, matching a fixed draw
// order with GreaterEqual. The wall is opaque, so output alpha is always one.
fn composite(mut winners: [(Sample, Vec4); 2], wall: f32) -> Vec3 {
    if winners[0].0.depth > winners[1].0.depth {
        winners.swap(0, 1);
    }
    let mut rgb = Vec3::Y;
    for (sample, rgba) in winners {
        if sample.owner != 0 && sample.depth >= wall {
            rgb = rgba.truncate() * rgba.w + rgb * (1. - rgba.w);
        }
    }
    rgb
}

#[test]
fn ordering_and_opacity_are_independent_at_each_sample() {
    let red = |depth, alpha| (Sample { owner: 1, depth }, Vec4::new(1., 0., 0., alpha));
    let blue = (
        Sample {
            owner: 1,
            depth: 0.5,
        },
        Vec4::new(0., 0., 1., 0.5),
    );
    let lanes = [0.75, 0.25, 0.5, 0.75].map(|z| composite([red(z, 0.5), blue], 0.1));
    assert_eq!(lanes[0], Vec3::new(0.5, 0.25, 0.25));
    assert_eq!(lanes[1], Vec3::new(0.25, 0.25, 0.5));
    assert_eq!(lanes[2], lanes[1]);
    assert_eq!(
        lanes.into_iter().sum::<Vec3>() / 4.,
        Vec3::new(0.375, 0.25, 0.375)
    );
    assert_eq!(
        composite([red(0.75, 0.), blue], 0.1),
        Vec3::new(0., 0.5, 0.5)
    );
    assert_eq!(composite([red(0.75, 1.), blue], 0.75), Vec3::X);
}

struct Pair {
    app: App,
    actors: [Entity; 2],
    cameras: [Entity; 2],
    wall: Entity,
    models: [Handle<VoxelModelAsset>; 2],
}

struct Frame {
    layers: [Vec<[Sample; 4]>; 2],
    wall: Vec<[f32; 4]>,
}

impl Frame {
    fn pixel(&self, model: &VoxelModelAsset, i: usize, opacity: [f32; 2]) -> [Vec3; 4] {
        std::array::from_fn(|lane| {
            let winners = std::array::from_fn(|instance| {
                let s = self.layers[instance][i][lane];
                let Some(item) = s.owner.checked_sub(1) else {
                    return (s, Vec4::ZERO);
                };
                let point = model.points[(item >> 1) as usize];
                let mut rgba = Vec4::from_array(point.color.to_f32_array());
                if item & 1 != 0 {
                    // Default black, fully opaque outline inherits the point alpha.
                    rgba = Vec4::W * rgba.w;
                }
                rgba.w *= opacity[instance];
                (s, rgba)
            });
            composite(winners, self.wall[i][lane])
        })
    }
}

// Only the overlap and slot probes opt into the alternate internal target.
// Leave their final SDR destinations and the default regression run intact.
fn trial_camera(app: &mut App, camera: Entity) -> Entity {
    if std::env::var_os("RWR_CAMERA_HDR").is_some() {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    camera
}

impl Pair {
    fn arms(opacity: f32, configure: impl FnOnce(&mut VoxelModelAsset)) -> Self {
        let mut app = headless();
        // The thick section presents opposite colours when turned around.
        let mut arm = crate::plugin_tests::arm();
        for p in &mut arm.points {
            p.color = match p.position.as_ivec3().z {
                1 => LinearRgba::RED,
                -1 => LinearRgba::BLUE,
                _ => LinearRgba::WHITE,
            };
        }
        configure(&mut arm);
        let model = app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(arm);
        Self::with_models(
            app,
            [model.clone(), model],
            crate::plugin_tests::clips(),
            "swing",
            opacity,
        )
    }

    fn with_models(
        mut app: App,
        models: [Handle<VoxelModelAsset>; 2],
        animations: VoxelAnimationAsset,
        clip: &str,
        opacity: f32,
    ) -> Self {
        let adapter = app
            .sub_app(RenderApp)
            .world()
            .resource::<RenderAdapterInfo>();
        eprintln!(
            "Independent surfaces on {} {:?}",
            adapter.name, adapter.backend
        );
        let clips = app
            .world_mut()
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(animations);
        let actors = models
            .clone()
            .map(|model| owners::spawn(&mut app, model, clips.clone(), clip, 0.));
        let cameras = [1, 2].map(|layer| {
            let image = target(&mut app, SIZE, SIZE);
            let camera = app
                .world_mut()
                .spawn((
                    Camera3d {
                        depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
                            | TextureUsages::TEXTURE_BINDING)
                            .into(),
                        ..default()
                    },
                    image,
                    Msaa::Sample4,
                    Tonemapping::None,
                    DebandDither::Disabled,
                    Transform::from_xyz(0., 1., 12.),
                    RenderLayers::layer(0).with(layer),
                ))
                .id();
            trial_camera(&mut app, camera)
        });
        let world = app.world_mut();
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::new(320., 320.));
        let material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::linear_rgb(0., 1., 0.),
                unlit: true,
                cull_mode: None,
                ..default()
            });
        let wall = world
            .spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                Transform::from_xyz(0., 1., -5.),
            ))
            .id();
        owners::wait_for_draws(&mut app, cameras[0], 2);
        for (i, camera) in cameras.into_iter().enumerate() {
            let draw = app.world().get::<Children>(actors[i]).unwrap()[0];
            app.world_mut()
                .entity_mut(draw)
                .insert(RenderLayers::layer(i + 1));
            app.world_mut()
                .entity_mut(camera)
                .insert(VoxelSurfaceOpacity::uniform(actors[i], opacity));
        }
        update_until(&mut app, |app| {
            cameras.iter().zip(actors).all(|(&camera, actor)| {
                let render_id = |e| app.world().get::<RenderEntity>(e).unwrap().id();
                let draw = app.world().get::<Children>(actor).unwrap()[0];
                surfaces(app).diverts(render_id(camera), render_id(draw))
            })
        });
        for camera in cameras {
            owners::wait_for_draws(&mut app, camera, 1);
        }
        // StandardMaterial may still be showing its fallback after the
        // voxel pipeline is ready. Check a corner covered only by the wall.
        assert!(
            (0..30).any(|_| {
                let pixels = super::capture(&mut app, cameras[0]);
                pixels[..4] == [0, 255, 0, 255]
            }),
            "Green wall did not render"
        );
        Self {
            app,
            actors,
            cameras,
            wall,
            models,
        }
    }

    fn model(&self) -> &VoxelModelAsset {
        self.app
            .world()
            .resource::<Assets<VoxelModelAsset>>()
            .get(&self.models[0])
            .unwrap()
    }

    fn frame(&mut self, poses: [Transform; 2], eye: f32, wall_z: f32) -> Frame {
        for (actor, pose) in self.actors.into_iter().zip(poses) {
            self.app.world_mut().entity_mut(actor).insert(pose);
        }
        for camera in self.cameras {
            self.app
                .world_mut()
                .entity_mut(camera)
                .insert(Transform::from_xyz(0., 1., eye).looking_at(Vec3::Y, Vec3::Y));
        }
        self.app
            .world_mut()
            .get_mut::<Transform>(self.wall)
            .unwrap()
            .translation
            .z = wall_z;
        self.app.update();
        let render = self.app.sub_app(RenderApp).world();
        let views = self
            .cameras
            .map(|c| self.app.world().get::<RenderEntity>(c).unwrap().id());
        let [a, b] = views.map(|view| &surfaces(&self.app).views[&view]);
        assert_ne!(a.owner.texture.id(), b.owner.texture.id());
        assert_ne!(a.depth.texture.id(), b.depth.texture.id());
        let layers = [a, b].map(|pair| samples(render, pair));
        let wall = scene_depth(&self.app, self.cameras[0]);
        let expected = 0.1 / (eye - wall_z).abs();
        assert!(wall.iter().flatten().all(|d| (d - expected).abs() < 1e-7));
        let models = self.app.world().resource::<Assets<VoxelModelAsset>>();
        for (i, (layer, pose)) in layers.iter().zip(poses).enumerate() {
            let model = models.get(&self.models[i]).unwrap();
            let skeleton = self
                .app
                .world()
                .get::<crate::components::SkeletonData>(self.actors[i])
                .unwrap();
            assert!(layer.iter().flatten().any(|s| s.owner != 0));
            for s in layer.iter().flatten().filter(|s| s.owner != 0) {
                let item = s.owner - 1;
                let point = model.points[(item >> 1) as usize];
                let local = skeleton.skin_matrices[point.bone_index as usize]
                    .transform_point3(point.position.as_vec3());
                let z = pose.transform_point(local).z;
                let bias = if item & 1 == 0 { 0. } else { 2.5 };
                let depth = 0.1 / ((eye - z).abs() + bias);
                assert!((s.depth - depth).abs() < 1e-7, "{s:?}, expected {depth}");
            }
        }
        Frame { layers, wall }
    }
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn two_surfaces_keep_independent_winners() {
    let mut pair = Pair::arms(0.5, |_| {});
    let aligned = [
        Transform::from_xyz(0., 0., 2.),
        Transform::from_xyz(0., 0., -2.).with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
    ];
    let half = [0.5; 2];
    let reference = pair.frame(aligned, 12., -5.);
    for (layer, z) in reference.layers.iter().zip([1, -1]) {
        let point = pair
            .model()
            .points
            .iter()
            .position(|p| p.position.as_ivec3() == IVec3::new(0, 1, z))
            .unwrap();
        for s in layer[CENTRE] {
            assert_eq!(s.owner as usize, 1 + 2 * point);
        }
    }
    let centre = |opacity| reference.pixel(pair.model(), CENTRE, opacity);
    assert_eq!(centre(half), [Vec3::new(0.5, 0.25, 0.25); 4]);
    assert_eq!(centre([0., 1.]), [Vec3::Z; 4]);
    assert_eq!(centre([1., 1.]), [Vec3::X; 4]);
    assert_eq!(centre([0., 0.]), [Vec3::Y; 4]);
    for (wall_z, expected) in [(0., Vec3::new(0.5, 0.5, 0.)), (5., Vec3::Y)] {
        let frame = pair.frame(aligned, 12., wall_z);
        for (actual, expected_layer) in frame.layers.iter().zip(&reference.layers) {
            assert_eq!(
                actual.iter().zip(expected_layer).position(|(a, b)| a != b),
                None
            );
        }
        assert_eq!(frame.pixel(pair.model(), CENTRE, half), [expected; 4]);
    }
    let reverse = pair.frame(aligned, -12., 5.);
    assert!(reverse.layers[1][CENTRE][0].depth > reverse.layers[0][CENTRE][0].depth);
    assert_eq!(reverse.pixel(pair.model(), CENTRE, [0.5, 1.]), [Vec3::X; 4]);

    let separate = pair.frame(separated(), 12., -5.);
    let [a, b] = &separate.layers;
    assert!(
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .all(|(x, y)| x.owner == 0 || y.owner == 0)
    );

    let crossing = pair.frame(crossing(), 12., -5.);
    check_crossing(&crossing, pair.model());
}

fn separated() -> [Transform; 2] {
    [-2.5, 2.5].map(|x| Transform::from_xyz(x, 0., 0.))
}

fn crossing() -> [Transform; 2] {
    [
        Transform::from_rotation(Quat::from_rotation_y(0.55)),
        // Break the symmetry so the near surface really changes within
        // pixels, independently of roundoff at otherwise coplanar points.
        Transform::from_xyz(0., 0., -0.12)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI - 0.55)),
    ]
}

fn check_crossing(frame: &Frame, model: &VoxelModelAsset) {
    let mut mixed = 0;
    let mut outlines = 0;
    let mut tips = 0;
    for (i, (a, b)) in frame.layers[0].iter().zip(&frame.layers[1]).enumerate() {
        let mut front = [false; 2];
        let colours = frame.pixel(model, i, [0.5; 2]);
        for ((x, y), rgb) in a.iter().zip(b).zip(colours) {
            if x.owner == 0 || y.owner == 0 {
                continue;
            }
            if x.owner % 2 == 0 && y.owner % 2 == 0 {
                assert_eq!(rgb, Vec3::Y * 0.25);
                outlines += 1;
            }
            if x.owner % 2 == 0 || y.owner % 2 == 0 {
                continue;
            }
            let [p, q] = [x, y].map(|s| {
                model.points[((s.owner - 1) >> 1) as usize]
                    .position
                    .as_ivec3()
            });
            if p.y == 4 && q.y == 4 {
                assert_eq!(rgb, Vec3::new(0.75, 1., 0.75));
                tips += 1;
            }
            if p.z == 1 && q.z == -1 && (x.depth - y.depth).abs() > 1e-6 {
                let nearest = usize::from(x.depth < y.depth);
                front[nearest] = true;
                assert_eq!(
                    rgb,
                    [Vec3::new(0.5, 0.25, 0.25), Vec3::new(0.25, 0.25, 0.5)][nearest]
                );
            }
        }
        if front == [true, true] {
            mixed += 1;
            let resolved = colours.into_iter().sum::<Vec3>() / 4.;
            assert!(resolved.x > 0. && resolved.z > 0.);
        }
    }
    eprintln!(
        "Within-pixel order changes {mixed}, outline overlaps {outlines}, tip overlaps {tips}"
    );
    assert!(mixed > 0 && outlines > 0 && tips > 0);
}
