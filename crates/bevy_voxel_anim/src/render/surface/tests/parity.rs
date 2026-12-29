//! Replay the 7C.7A camera through the live camera schedule. Set `RWR_SURFACE_OUTPUT`
//! to a fresh directory to retain premultiplied RGBA8 captures for inspection.
use super::{
    capture_draws,
    composite::scene_depth,
    headless,
    owners::{reference_camera, select, spawn, vanilla, wait_for_draws},
    readback::{Sample, samples},
    surfaces, update_until,
};
use crate::{VoxelSurfaceOpacity, components::AnimationPlayer};
use bevy::{
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::{RenderApp, renderer::RenderAdapterInfo, sync_world::RenderEntity},
};
use bevy_rwr_assets::{
    VoxelAnimationAsset, VoxelModelAsset, parse_animation_asset, parse_voxel_model,
};
use std::{fs, path::PathBuf};

const WIDTH: usize = 512;
const BACKGROUND: Color = Color::linear_rgb(0.012, 0.022, 0.045);
const TEAL: Color = Color::linear_rgb(0.03, 0.42, 0.48);

/// Match the synthetic blocker in the replay, including the [140,282) ×
/// [379,408) pixel bounds. Reverse-Z depth = near / distance.
pub(super) fn obstacle(app: &mut App) -> Entity {
    let distance = 0.1 / 0.9;
    let pixel = distance * 19f32.to_radians().tan() / 256.;
    let world = app.world_mut();
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(Rectangle::new(142. * pixel, 29. * pixel));
    let material = world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: TEAL,
            unlit: true,
            ..default()
        });
    world
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_xyz(-45. * pixel, 29. - 137.5 * pixel, 108. - distance),
            Visibility::Hidden,
        ))
        .id()
}

struct Replay {
    app: App,
    camera: Entity,
    cowboy: Entity,
    agent: Entity,
    blocker: Entity,
    speed: f32,
    end: f32,
    output: Option<PathBuf>,
}

impl Replay {
    fn new(suite: &str) -> Self {
        let mut app = headless();
        let camera = reference_camera(&mut app);
        // Preserve the replay’s exact teal on the unlit StandardMaterial.
        app.world_mut()
            .entity_mut(camera)
            .insert((Tonemapping::None, DebandDither::Disabled));
        let adapter = app
            .sub_app(RenderApp)
            .world()
            .resource::<RenderAdapterInfo>();
        eprintln!("Surface replay on {} {:?}", adapter.name, adapter.backend);
        let output = std::env::var_os("RWR_SURFACE_OUTPUT").map(|base| {
            let dir = PathBuf::from(base)
                .join(format!("{:?}", adapter.backend))
                .join(suite);
            fs::create_dir_all(&dir).unwrap();
            assert!(
                dir.read_dir().unwrap().next().is_none(),
                "Use a fresh replay directory"
            );
            dir
        });
        let animations = parse_animation_asset(&vanilla("soldier_animations.xml")).unwrap();
        let clip = &animations.clips[animations.name_to_index["running"]];
        let (speed, end) = (clip.speed, clip.end_time);
        let clips = app
            .world_mut()
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(animations);
        let mut character = |name| {
            let model = parse_voxel_model(&vanilla(name)).unwrap();
            let handle = app
                .world_mut()
                .resource_mut::<Assets<VoxelModelAsset>>()
                .add(model);
            spawn(&mut app, handle, clips.clone(), "running", 0.)
        };
        let cowboy = character("soldier_cowboy_pink.xml");
        let agent = character("soldier_agent_female.xml");
        let blocker = obstacle(&mut app);
        wait_for_draws(&mut app, camera, 2);
        app.world_mut()
            .get_mut::<AnimationPlayer>(agent)
            .unwrap()
            .time = 0.35;
        Self {
            app,
            camera,
            cowboy,
            agent,
            blocker,
            speed,
            end,
            output,
        }
    }

    fn visible(&mut self, entity: Entity, visible: bool) {
        *self.app.world_mut().get_mut::<Visibility>(entity).unwrap() = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    fn frame(&mut self, name: &str, draws: u32) -> Vec<u8> {
        self.app.update();
        let pixels = capture_draws(&mut self.app, self.camera, draws);
        assert_eq!(pixels.len(), WIDTH * WIDTH * 4);
        if let Some(out) = &self.output {
            fs::write(out.join(format!("{name}.rgba")), &pixels).unwrap();
        }
        pixels
    }

    fn fade(&mut self, name: &str, draws: u32, opacity: f32) -> Vec<u8> {
        let world = self.app.world();
        let draw = world.get::<Children>(self.cowboy).unwrap()[0];
        let view = world.get::<RenderEntity>(self.camera).unwrap().id();
        let id = world.get::<RenderEntity>(draw).unwrap().id();
        self.app
            .world_mut()
            .entity_mut(self.camera)
            .insert(VoxelSurfaceOpacity::uniform(self.cowboy, opacity));
        update_until(&mut self.app, |app| surfaces(app).diverts(view, id));
        let pixels = self.frame(name, draws);
        assert!(surfaces(&self.app).diverts(view, id));
        pixels
    }

    fn set_pose(&mut self, frame: u16) {
        let time = (f32::from(frame) / 30. * self.speed).rem_euclid(self.end);
        self.app
            .world_mut()
            .get_mut::<AnimationPlayer>(self.cowboy)
            .unwrap()
            .time = time;
    }

    fn run(&mut self, name: &str, clear: Color, agent: Option<Vec3>) {
        self.app
            .world_mut()
            .get_mut::<Camera>(self.camera)
            .unwrap()
            .clear_color = ClearColorConfig::Custom(clear);
        self.visible(self.agent, agent.is_some());
        if let Some(pos) = agent {
            self.app
                .world_mut()
                .get_mut::<Transform>(self.agent)
                .unwrap()
                .translation = pos;
        }
        let blocked = agent.is_some();
        self.visible(self.blocker, blocked);
        self.visible(self.cowboy, false);
        self.app
            .world_mut()
            .entity_mut(self.camera)
            .remove::<VoxelSurfaceOpacity>();
        let draws = u32::from(agent.is_some());
        if blocked {
            // StandardMaterial can finish compiling later than the voxel pipeline.
            let i = (390 * WIDTH + 150) * 4;
            let ready = (0..30).any(|_| {
                self.app.update();
                capture_draws(&mut self.app, self.camera, draws)[i + 1] > 150
            });
            assert!(ready, "Opaque mesh did not render");
        }
        let absent = self.frame(&format!("{name}-absent"), draws);
        let rear = agent.map(|_| select(&mut self.app, self.camera, self.agent, 1.));
        self.visible(self.cowboy, true);
        let mut worst = 0;
        let mut mixed = 0;
        for i in 0..12u16 {
            let key = format!("{name}-{i:02}");
            self.set_pose(i);
            self.app
                .world_mut()
                .entity_mut(self.camera)
                .remove::<VoxelSurfaceOpacity>();
            let opaque = self.frame(&format!("{key}-ordinary"), draws + 1);
            let zero = self.fade(&format!("{key}-zero"), draws + 1, 0.);
            let before = scene_depth(&self.app, self.camera);
            let half = self.fade(&format!("{key}-half"), draws + 1, 0.5);
            let camera = self.camera;
            let check_depth = |app: &App| {
                let after = scene_depth(app, camera);
                assert_eq!(
                    before
                        .iter()
                        .zip(after)
                        .position(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits)),
                    None,
                    "{key} scene depth"
                );
            };
            check_depth(&self.app);
            let full = self.fade(&format!("{key}-full"), draws + 1, 1.);
            check_depth(&self.app);
            exact(&key, &zero, &absent);
            exact(&key, &full, &opaque);
            if blocked {
                check_blocker(&before, &absent, &half, &full);
            }
            let (peak, outliers) = midpoint(&absent, &half, &full);
            worst = worst.max(peak);
            if !outliers.is_empty() {
                mixed += outliers.len();
                verify_mixed_pixels(
                    self,
                    rear.as_ref()
                        .expect("Single actor must match within one byte"),
                    &outliers,
                );
            }
        }

        eprintln!(
            "{name}: 12 poses, peak channel error {worst}, {mixed} mixed pixels over one byte"
        );
        if blocked && self.output.is_some() {
            // Eight running cycles in 4.5 s for the optional 30 FPS review loop.
            for i in 0..135u16 {
                self.set_pose(i);
                let opacity = (1. - (f32::from(i) / 135. * std::f32::consts::TAU).cos()) * 0.5;
                self.fade(&format!("motion-{name}-{i:03}"), draws + 1, opacity);
            }
        }
    }
}

fn exact(key: &str, actual: &[u8], expected: &[u8]) {
    assert_eq!(actual.len(), expected.len());
    let first = actual.iter().zip(expected).position(|(x, y)| x != y);
    assert_eq!(first, None, "{key}: first differing byte");
}

fn check_blocker(depth: &[[f32; 4]], absent: &[u8], half: &[u8], full: &[u8]) {
    for (i, samples) in depth.iter().enumerate() {
        let blocked = (140..282).contains(&(i % WIDTH)) && (379..408).contains(&(i / WIDTH));
        assert!(
            samples.iter().all(|&d| if blocked {
                (d - 0.9).abs() < 0.0001
            } else {
                d < 0.1
            }),
            "blocker at {i}: {samples:?}"
        );
        if blocked {
            let pixel = i * 4..i * 4 + 4;
            assert_eq!(absent[pixel.clone()], Srgba::from(TEAL).to_u8_array());
            assert_eq!(absent[pixel.clone()], half[pixel.clone()]);
            assert_eq!(absent[pixel.clone()], full[pixel]);
        }
    }
}

fn midpoint(absent: &[u8], half: &[u8], full: &[u8]) -> (u8, Vec<usize>) {
    let mut indices = Vec::new();
    let mut worst = 0;
    for (i, ((a, b), c)) in absent
        .as_chunks::<4>()
        .0
        .iter()
        .zip(half.as_chunks::<4>().0)
        .zip(full.as_chunks::<4>().0)
        .enumerate()
    {
        let linear = |v| LinearRgba::from(Srgba::from_u8_array(v));
        let expected = Srgba::from(linear(*a).mix(&linear(*c), 0.5)).to_u8_array();
        assert!(expected[3].abs_diff(b[3]) <= 1, "alpha at {i}");
        let delta = expected
            .iter()
            .zip(b)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap();
        assert!(delta <= 2, "pixel {i}: expected {expected:?}, got {b:?}");
        worst = worst.max(delta);
        if delta > 1 {
            indices.push(i);
        }
    }
    (worst, indices)
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter and vanilla assets under RWR_DIR"]
fn moving_cowboy_matches_opaque_and_absent_controls() {
    let mut replay = Replay::new("poses");
    replay.run("clear", Color::NONE, None);
    replay.run("black", Color::BLACK, None);
    replay.run("white", Color::WHITE, None);
    replay.run("rear", BACKGROUND, Some(Vec3::new(-12., 0., -43.)));
    replay.run("cross", BACKGROUND, Some(Vec3::new(-8., -1., 6.)));
}

// The target stores each opaque sample in sRGB8, blends and stores it again,
// then resolves. A midpoint computed from the two already resolved images
// can differ by two levels at a boundary. Keep the one-byte limit elsewhere.
fn verify_mixed_pixels(replay: &Replay, rear: &[[Sample; 4]], indices: &[usize]) {
    let app = &replay.app;
    let camera = app.world().get::<RenderEntity>(replay.camera).unwrap().id();
    let front = samples(
        app.sub_app(RenderApp).world(),
        &surfaces(app).views[&camera],
    );
    let mixed = |pixel: &[Sample; 4]| pixel.iter().any(|s| s.owner != pixel[0].owner);
    for &i in indices {
        assert!(
            mixed(&front[i]) || mixed(&rear[i]),
            "Unexpected midpoint at solid pixel {i}"
        );
    }
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter and vanilla assets under RWR_DIR"]
fn authored_alpha_applies_to_cowboy_and_outline() {
    let mut replay = Replay::new("alpha");
    replay.visible(replay.agent, false);
    replay
        .app
        .world_mut()
        .get_mut::<Camera>(replay.camera)
        .unwrap()
        .clear_color = ClearColorConfig::Custom(Color::NONE);
    let clips = replay
        .app
        .world()
        .get::<crate::components::AnimationSet>(replay.cowboy)
        .unwrap()
        .0
        .clone();
    for alpha in [0u8, 192] {
        replay.visible(replay.cowboy, false);
        let mut model = parse_voxel_model(&vanilla("soldier_cowboy_pink.xml")).unwrap();
        for point in &mut model.points {
            point.color.alpha = f32::from(alpha) / 255.;
        }
        let handle = replay
            .app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(model);
        replay.cowboy = spawn(&mut replay.app, handle, clips.clone(), "running", 0.);
        update_until(&mut replay.app, |a| {
            a.world().get::<Children>(replay.cowboy).is_some()
        });
        let hits = select(&mut replay.app, replay.camera, replay.cowboy, 1.);
        let outline = hits
            .iter()
            .filter(|p| p.iter().all(|s| s.owner != 0 && s.owner % 2 == 0))
            .count();
        assert!(outline > 0);
        for (label, opacity, expected) in [("half", 0.5, alpha / 2), ("full", 1., alpha)] {
            let image = replay.fade(&format!("alpha{alpha}-{label}"), 1, opacity);
            for (pixel, samples) in image.as_chunks::<4>().0.iter().zip(&hits) {
                let coverage = samples.iter().filter(|s| s.owner != 0).count();
                assert_eq!(usize::from(pixel[3]), coverage * usize::from(expected) / 4);
                if pixel[3] == 0 {
                    assert_eq!(pixel, &[0; 4]);
                }
            }
        }
        eprintln!("Alpha {alpha}: {outline} solid outline pixels");
    }
}
