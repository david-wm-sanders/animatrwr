//! Exercise pooled point fetches and shared index growth without a window.

use bevy::{
    app::ScheduleRunnerPlugin,
    camera::{RenderTarget, ScalingMode},
    pbr::RenderMaterialInstances,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        material_bind_groups::{MaterialBindGroupAllocators, RenderMaterialBindings},
        render_asset::RenderAssets,
        render_resource::{BindGroupId, BufferId, TextureFormat},
        storage::GpuShaderBuffer,
        sync_world::MainEntity,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use bevy_rwr_assets::{VoxelPoint, parse_animation_asset, parse_voxel_model};
use bevy_voxel_anim::{
    BillboardBuffers, BoneColorOverride, SkinnedBillboardMaterial, SkinnedUniforms, VoxelCount,
    VoxelDraws, VoxelGeometryCache, prelude::*,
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
    green: Handle<VoxelModelAsset>,
    left: Entity,
    twins: [Entity; 2],
    edge: Entity,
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
    let green = models.add(model(1, LinearRgba::GREEN)?);
    let left = spawn_voxel_character(
        &mut commands,
        green.clone(),
        animation.clone(),
        "swing",
        Transform::from_xyz(-3., 0., 0.),
    );
    // Adjacent to the green point, an equal-sized model swings its tip
    // from (0, 3) to (1, 2). Only the enlarged outline of the third
    // instance can enter the right edge of the 12-unit-wide viewport.
    let mut tip = model(1, LinearRgba::WHITE)?;
    tip.points[0].position = VoxelPosition::new(0, 3, 0)?;
    tip.points[0].bone_index = 1;
    let tip = models.add(tip);
    let [upper, lower, edge] =
        [(0., 0., -1.75), (1., -1., -3.25), (0., 7.5, -3.)].map(|(time, x, y)| {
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
        green,
        left,
        twins: [upper, lower],
        edge,
        right,
        shot: 0,
        wait: Some(30),
    });
    Ok(())
}

// The upper twin stays paused throughout. After the first readback move
// the lower twin to another key and change only its appearance.
fn configure_instances(
    mut commands: Commands,
    scene: Res<Scene>,
    children: Query<&Children>,
    mut passes: Query<&mut SkinnedUniforms>,
    mut players: Query<(
        &mut bevy_voxel_anim::components::AnimationPlayer,
        &mut Transform,
    )>,
    mut configured: Local<Option<usize>>,
) -> Result {
    if scene.shot > 1 || *configured == Some(scene.shot) {
        return Ok(());
    }
    let [upper, lower] = scene.twins;
    if scene.shot == 0 {
        for child in children.get(upper)?.iter() {
            passes.get_mut(child)?.outline_color = Vec4::new(1., 0., 1., 1.);
        }
        for child in children.get(scene.edge)?.iter() {
            let mut appearance = passes.get_mut(child)?;
            appearance.point_size = 1.;
            appearance.outline_offset = 1.25;
            appearance.outline_color = Vec4::new(0., 1., 1., 1.);
        }
    } else {
        let (mut player, mut transform) = players.get_mut(lower)?;
        player.time = 0.;
        transform.translation.y = -4.25;
    }
    let first = scene.shot == 0;
    for child in children.get(lower)?.iter() {
        let mut appearance = passes.get_mut(child)?;
        appearance.point_size = if first { 1. } else { 1.25 };
        appearance.outline_offset = 0.25;
        appearance.outline_color = if first {
            Vec4::new(1., 1., 0., 1.)
        } else {
            Vec4::new(0.0019, 0.25, 0.5, 0.75)
        };
        commands.entity(child).insert(BoneColorOverride(first));
    }
    *configured = Some(scene.shot);
    Ok(())
}

fn check_ranges(
    scene: Res<Scene>,
    children: Query<&Children>,
    draws: VoxelDraws,
    materials: Res<Assets<SkinnedBillboardMaterial>>,
) -> Result {
    if scene.wait != Some(0) {
        return Ok(());
    }
    assert_eq!(materials.len(), 1);
    if scene.shot >= 3 {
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

fn check_twins(pixels: &[[u8; 4]], first: bool) {
    let at = |x: usize, y: usize| pixels[192 * y + x];
    // 16 pixels per world unit. Check the surface and outline boundaries.
    assert_eq!(at(96, 28), [255; 4]);
    for x in [83, 109] {
        assert_eq!(at(x, 28), [255, 0, 255, 255]);
    }
    let (x, half_width) = if first { (96, 8) } else { (80, 10) };
    let surface = if first {
        [255_u8, 196, 89, 255]
    } else {
        [255; 4]
    };
    for i in x - half_width..x + half_width {
        assert!(
            at(i, 68)
                .into_iter()
                .zip(surface)
                .all(|(a, b)| a.abs_diff(b) <= 1)
        );
    }
    for i in [x - half_width - 1, x + half_width] {
        // Linear [0, 64, 128, 191] becomes [0, 137, 188, 191] on the sRGB target.
        let expected = if first {
            [255, 255, 0, 255]
        } else {
            [0, 137, 188, 191]
        };
        let pixel = at(i, 68);
        assert!(
            pixel
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "{pixel:?}"
        );
    }
    assert_eq!(at(187, 48), [0; 4]);
    for i in 188..192 {
        assert_eq!(at(i, 48), [0, 255, 255, 255]);
    }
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
    if scene.shot >= 3 {
        // Bones 0 and 1 use linear (1, 0.2, 0.2) and (1, 0.55, 0.1).
        // Allow a one-byte rounding difference on the sRGB target.
        let near = |expected: [u8; 4]| {
            pixels
                .iter()
                .filter(|pixel| pixel.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 1))
                .count()
        };
        assert_eq!(near([255, 196, 89, 255]), 24 * 24);
        if scene.shot == 4 {
            assert_eq!(near([255, 124, 124, 255]), 8 * 24 * 24);
            exit.write(AppExit::Success);
            return Ok(());
        }
        assert_eq!(near([255, 124, 124, 255]), 24 * 24);
        // Grow only the pose table from eight rows to sixteen. The ninth
        // character must read a new row while still using the original page.
        for x in -3_i16..=3 {
            spawn_voxel_character(
                &mut commands,
                scene.green.clone(),
                scene.animation.clone(),
                "swing",
                Transform::from_xyz(f32::from(x) * 1.625, 2., 0.),
            );
        }
        scene.shot += 1;
        scene.wait = Some(8);
        return Ok(());
    }
    check_twins(pixels, scene.shot == 0);
    let white = 24 * 24 + if scene.shot == 0 { 0 } else { 20 * 20 };
    assert_eq!(area([255; 4]), white);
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
            commands.entity(scene.edge).despawn();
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

#[derive(Debug, PartialEq, Eq)]
struct Binding {
    material: bevy::asset::UntypedAssetId,
    page: BufferId,
    poses: BufferId,
    group: BindGroupId,
}

// Follow the same lookup as SetMaterialBindGroup<3>. Capture the actual GPU
// identities after preparation, independently of the main-world handles.
fn observe_binding(
    draws: Query<(&MainEntity, &BillboardBuffers)>,
    instances: Res<RenderMaterialInstances>,
    bindings: Res<RenderMaterialBindings>,
    allocators: Res<MaterialBindGroupAllocators>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
) -> Option<Binding> {
    let (entity, pair) = draws.iter().next()?;
    let material = instances.instances.get(entity)?.asset_id;
    let allocator = allocators.get(&material.type_id())?;
    let slab = allocator.get(bindings.get(&material)?.group)?;
    Some(Binding {
        material,
        page: buffers.get(pair.points.id())?.buffer.id(),
        poses: buffers.get(&pair.poses)?.buffer.id(),
        group: slab.bind_group()?.id(),
    })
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
    .add_systems(
        Update,
        configure_instances
            .after(VoxelAnimSet::Spawn)
            .before(VoxelAnimSet::Animate),
    )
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
    let (sender, receiver) = std::sync::mpsc::channel();
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        observe_binding
            .pipe(move |In(sample): In<Option<Binding>>| {
                if let Some(binding) = sample {
                    sender.send(binding).unwrap();
                }
            })
            .in_set(RenderSystems::Cleanup),
    );
    assert_eq!(app.run(), AppExit::Success);
    let mut history: Vec<_> = receiver.try_iter().collect();
    history.dedup();
    let mut page_grew = false;
    let mut poses_grew = false;
    for pair in history.windows(2) {
        let [before, after] = [&pair[0], &pair[1]];
        assert_eq!(before.material, after.material);
        assert_ne!(before.group, after.group);
        page_grew |= before.page != after.page && before.poses == after.poses;
        poses_grew |= before.poses != after.poses && before.page == after.page;
    }
    assert!(page_grew && poses_grew, "{history:?}");
}
