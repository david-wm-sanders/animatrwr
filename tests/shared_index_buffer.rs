//! Exercise pooled point fetches and shared index growth without a window.

use bevy::{
    app::ScheduleRunnerPlugin,
    camera::{RenderTarget, ScalingMode},
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use bevy_rwr_assets::{VoxelPoint, parse_animation_asset, parse_voxel_model};
use bevy_voxel_anim::{
    SkinnedBillboardMaterial, VoxelCount, VoxelDraws, VoxelGeometryCache, prelude::*,
};
use std::time::{Duration, Instant};

const ARM: &str = include_str!("../crates/bevy_voxel_anim/examples/assets/arm.model");
const ANIMATION: &str = include_str!("../crates/bevy_voxel_anim/examples/assets/arm.animations");

// Only the final point is in the camera's field of view. Its second triangle
// needs index 65,535 when the model has exactly 16,384 points.
fn model(points: u16, color: LinearRgba) -> std::io::Result<VoxelModelAsset> {
    let mut model = parse_voxel_model(ARM)?;
    model.points.clear();
    for i in 0..points - 1 {
        model.points.push(VoxelPoint {
            position: VoxelPosition::new(
                i32::from(i % 32),
                12 + i32::from(i / 32 % 32),
                i32::from(i / 1024),
            )
            .map_err(std::io::Error::other)?,
            color: LinearRgba::WHITE,
            bone_index: 0,
        });
    }
    model.points.push(VoxelPoint {
        position: VoxelPosition::new(0, 0, 0).map_err(std::io::Error::other)?,
        color,
        bone_index: 0,
    });
    model.point_count = model.points.len();
    Ok(model)
}

#[derive(Resource)]
struct Scene {
    target: Handle<Image>,
    animation: Handle<VoxelAnimationAsset>,
    left: Entity,
    twins: [Entity; 2],
    right: Entity,
    shot: usize,
    wait: Option<u8>,
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut models: ResMut<Assets<VoxelModelAsset>>,
    mut clips: ResMut<Assets<VoxelAnimationAsset>>,
) -> Result {
    let target = images.add(Image::new_target_texture(
        192,
        96,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 6.,
            },
            ..OrthographicProjection::default_3d()
        }),
        RenderTarget::Image(target.clone().into()),
        Transform::from_xyz(0., 0., 50.),
        Msaa::Off,
    ));
    let animation = clips.add(parse_animation_asset(ANIMATION)?);
    let left = spawn_voxel_character(
        &mut commands,
        models.add(model(1, LinearRgba::GREEN)?),
        animation.clone(),
        "swing",
        Transform::from_xyz(-3., 0., 0.),
    );
    // Adjacent to the green point, an equal-sized model swings its tip
    // from (0, 3) to (1, 2). Both instances should stay on the centre line.
    let mut tip = model(1, LinearRgba::WHITE)?;
    tip.points[0].position = VoxelPosition::new(0, 3, 0)?;
    tip.points[0].bone_index = 1;
    let tip = models.add(tip);
    let twins = [(0., 0., -1.75), (1., -1., -3.25)].map(|(time, x, y)| {
        spawn_voxel_character_with_playback(
            &mut commands,
            tip.clone(),
            animation.clone(),
            Transform::from_xyz(x, y, 0.),
            bevy_voxel_anim::components::AnimationPlayer {
                clip_name: "swing".into(),
                time,
                playing: false,
                speed: 1.,
            },
        )
    });
    let right = spawn_voxel_character(
        &mut commands,
        models.add(model(16_384, LinearRgba::RED)?),
        animation.clone(),
        "swing",
        Transform::from_xyz(3., 0., 0.),
    );
    commands.insert_resource(Scene {
        target,
        animation,
        left,
        twins,
        right,
        shot: 0,
        wait: Some(30),
    });
    Ok(())
}

fn check_ranges(
    scene: Res<Scene>,
    children: Query<&Children>,
    draws: VoxelDraws,
    materials: Res<Assets<SkinnedBillboardMaterial>>,
) -> Result {
    if scene.wait != Some(0) || scene.shot == 3 {
        return Ok(());
    }
    // Taking a snapshot also verifies the main and outline agree on their range.
    let range = |root| -> Result<bevy_voxel_anim::PointAllocation> {
        Ok(draws
            .snapshot(children.get(root)?, &materials)?
            .allocation()
            .clone())
    };
    let left = range(scene.left)?;
    let [first, second] = scene.twins.map(range);
    let tip = first?;
    let right = range(scene.right)?;
    assert_eq!(tip, second?);
    assert_eq!(left.id(), tip.id());
    assert_eq!(right.id(), tip.id());
    assert_eq!(left.point_count(), tip.point_count());
    assert_eq!(left.point_offset().abs_diff(tip.point_offset()), 1);
    assert!(right.point_offset() > 0);
    Ok(())
}

fn check_twins(pixels: &[[u8; 4]]) {
    for y in [28, 68] {
        let centre = 192 * y + 96;
        assert_eq!(pixels[centre], [255; 4]);
        for edge in [centre - 13, centre + 13] {
            assert_eq!(pixels[edge], [0, 0, 0, 255]);
        }
    }
    assert_eq!(
        pixels.iter().filter(|&&p| p == [255; 4]).count(),
        2 * 24 * 24
    );
}

fn inspect(
    event: On<ScreenshotCaptured>,
    mut scene: ResMut<Scene>,
    mut commands: Commands,
    mut models: ResMut<Assets<VoxelModelAsset>>,
    cache: Res<VoxelGeometryCache>,
    counts: Query<&VoxelCount>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let pixels = event
        .image
        .data
        .as_ref()
        .ok_or("Missing screenshot pixels")?
        .as_chunks::<4>()
        .0;
    let area = |color: [u8; 4]| pixels.iter().filter(|&&p| p == color).count();
    if scene.shot == 3 {
        // Bones 0 and 1 use linear (1, 0.2, 0.2) and (1, 0.55, 0.1).
        // Allow a one-byte rounding difference on the sRGB target.
        let near = |expected: [u8; 4]| {
            pixels
                .iter()
                .filter(|pixel| pixel.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 1))
                .count()
        };
        assert_eq!(near([255, 124, 124, 255]), 24 * 24);
        assert_eq!(near([255, 196, 89, 255]), 24 * 24);
        exit.write(AppExit::Success);
        return Ok(());
    }
    check_twins(pixels);
    assert_eq!(area([0, 255, 0, 255]), 24 * 24);
    let large = scene.shot == 1;
    let right = if large {
        [0, 0, 255, 255]
    } else {
        [255, 0, 0, 255]
    };
    assert_eq!(area(right), 24 * 24, "shot {}", scene.shot);
    assert_eq!(
        cache.shared_index_buffer_capacity(),
        if scene.shot == 0 { 16_384 } else { 32_768 }
    );
    let bytes = if scene.shot == 0 { 196_608 } else { 786_432 };
    assert_eq!(cache.shared_index_buffer_bytes(), bytes);
    assert_eq!(cache.payload_bytes(), cache.point_count() * 8 + bytes);
    let &VoxelCount(points) = counts.get(scene.right)?;
    match scene.shot {
        0 | 1 => {
            assert_eq!(points, if large { 16_385 } else { 16_384 });
            commands.entity(scene.right).despawn();
            let next = if large {
                model(16_384, LinearRgba::RED)
            } else {
                model(16_385, LinearRgba::BLUE)
            };
            scene.right = spawn_voxel_character(
                &mut commands,
                models.add(next?),
                scene.animation.clone(),
                "swing",
                Transform::from_xyz(3., 0., 0.),
            );
        }
        _ => {
            assert_eq!(points, 16_384);
            commands.entity(scene.right).despawn();
            for twin in scene.twins {
                commands.entity(twin).despawn();
            }
            let mut second = model(1, LinearRgba::GREEN)?;
            second.points[0].bone_index = 1;
            commands.insert_resource(VoxelRenderSettings {
                bypass_skinning: true,
                bone_colors: true,
            });
            scene.right = spawn_voxel_character(
                &mut commands,
                models.add(second),
                scene.animation.clone(),
                "swing",
                Transform::from_xyz(3., 0., 0.),
            );
        }
    }
    scene.shot += 1;
    scene.wait = Some(8);
    Ok(())
}

#[test]
#[ignore = "requires a graphics adapter"]
fn small_and_large_draws_survive_index_growth_and_respawn() {
    let start = Instant::now();
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
        ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)),
        VoxelAnimPlugin,
    ))
    .add_systems(Startup, setup)
    .add_systems(PostUpdate, check_ranges.after(TransformSystems::Propagate))
    .add_systems(
        Last,
        move |mut commands: Commands, mut scene: ResMut<Scene>| {
            assert!(start.elapsed() < Duration::from_secs(40));
            if let Some(wait) = scene.wait {
                scene.wait = wait.checked_sub(1);
                if wait == 0 {
                    commands
                        .spawn(Screenshot::image(scene.target.clone()))
                        .observe(inspect);
                }
            }
        },
    );
    assert_eq!(app.run(), AppExit::Success);
}
