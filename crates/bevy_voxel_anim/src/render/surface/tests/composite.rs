//! Known colours and axial depths make double blending and accidental depth writes visible.
use super::{
    capture_draws, headless,
    owners::{select, spawn, wait_for_draws},
    readback, surfaces, target,
};
use crate::{
    SkinnedUniforms, SurfaceFade, VoxelSurfaceOpacity,
    components::AnimationPlayer,
    prelude::{VoxelAnimationAsset, VoxelModelAsset},
};
use bevy::{
    prelude::*,
    render::{
        RenderApp, render_resource::TextureUsages, sync_world::RenderEntity,
        view::ViewDepthStencilTexture,
    },
};

const CENTRE: usize = 128 * 256 + 128;

fn scene() -> (App, Entity) {
    let mut app = headless();
    let image = target(&mut app, 256, 256);
    let camera = app
        .world_mut()
        .spawn((
            Camera3d {
                // The test inspects the stored scene depth after the pass.
                depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            Camera {
                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            image,
            Msaa::Sample4,
            Transform::from_xyz(0., 1., 12.),
        ))
        .id();
    (app, camera)
}

fn arm(app: &mut App, color: LinearRgba) -> Entity {
    let mut arm = crate::plugin_tests::arm();
    for point in &mut arm.points {
        point.color = color;
    }
    let model = app
        .world_mut()
        .resource_mut::<Assets<VoxelModelAsset>>()
        .add(arm);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<VoxelAnimationAsset>>()
        .add(crate::plugin_tests::clips());
    spawn(app, model, clips, "swing", 0.)
}

pub(super) fn scene_depth(app: &App, camera: Entity) -> Vec<[f32; 4]> {
    let view = app.world().get::<RenderEntity>(camera).unwrap().id();
    let render = app.sub_app(RenderApp).world();
    let depth = render.get::<ViewDepthStencilTexture>(view).unwrap();
    readback::with_depth(
        render,
        &surfaces(app).views[&view],
        &depth.texture().create_view(&default()),
    )
    .into_iter()
    .map(|p| p.map(|s| s.depth))
    .collect()
}

fn check_pixel(bytes: &[u8], i: usize, expected: [u8; 4]) {
    let actual = &bytes[i * 4..i * 4 + 4];
    assert!(
        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
        "Pixel {i}: {actual:?}, expected {expected:?}"
    );
}

// A single tip leaves every edge observable. At 90 degrees and depth 16
// the 256-pixel image has eight pixels per unit. Widths 1.5 and 2 cover
// exactly 12 and 16 pixels, so no sample straddles either boundary.
fn check_tip(pixels: &[u8], x: usize, y: usize, fill: [u8; 4]) {
    for i in 0..256 * 256 {
        let inside = |half: usize| {
            (x - half..x + half).contains(&(i % 256)) && (y - half..y + half).contains(&(i / 256))
        };
        let expected = if inside(6) {
            fill
        } else if inside(8) {
            [0, 0, 0, 255]
        } else {
            [0; 4]
        };
        check_pixel(pixels, i, expected);
    }
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn vertex_and_compute_agree_on_tip_corners_palette_and_layers() {
    use super::{headless_path, screenshot, update_until};
    use crate::{VoxelPath, VoxelRenderPreferences, VoxelRenderSettings, VoxelRenderStatus};
    use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};

    for path in [VoxelPath::VertexDirect, VoxelPath::ComputeDirect] {
        let mut app = headless_path(VoxelRenderPreferences::new(path, default()), |_| {});
        let image = target(&mut app, 256, 256);
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Camera {
                    clear_color: ClearColorConfig::Custom(Color::NONE),
                    ..default()
                },
                Projection::Perspective(PerspectiveProjection {
                    fov: std::f32::consts::FRAC_PI_2,
                    ..default()
                }),
                Tonemapping::None,
                DebandDither::Disabled,
                image,
                Msaa::Sample4,
                Transform::from_xyz(0., 0., 16.),
            ))
            .id();
        let mut tip = crate::plugin_tests::arm();
        tip.points
            .retain(|p| p.position.as_ivec3() == IVec3::new(0, 4, 0));
        assert_eq!(tip.points.len(), 1);
        tip.point_count = 1;
        let model = app
            .world_mut()
            .resource_mut::<Assets<VoxelModelAsset>>()
            .add(tip);
        let clips = app
            .world_mut()
            .resource_mut::<Assets<VoxelAnimationAsset>>()
            .add(crate::plugin_tests::clips());
        let actor = spawn(&mut app, model, clips, "swing", 0.);
        update_until(&mut app, |app| {
            app.world()
                .resource::<VoxelRenderStatus>()
                .view(camera)
                .is_some_and(|r| r.active() == Some(path) && r.submitted() == 1)
        });
        let draw = app.world().get::<Children>(actor).unwrap()[0];
        app.world_mut()
            .get_mut::<SkinnedUniforms>(draw)
            .unwrap()
            .outline_offset = 0.25;
        // Rest tip at (0,4,0), authored sRGB orange (1, 0.5, 0).
        app.update();
        check_tip(&screenshot(&mut app, camera), 128, 96, [255, 128, 0, 255]);

        // Swing ends at (2,2,0). Bone 1 has linear colour (1,0.55,0.1).
        app.world_mut()
            .get_mut::<AnimationPlayer>(actor)
            .unwrap()
            .time = 1.;
        app.world_mut()
            .resource_mut::<VoxelRenderSettings>()
            .bone_colors = true;
        app.update();
        let bone = [255, 196, 89, 255];
        check_tip(&screenshot(&mut app, camera), 144, 112, bone);
        if path == VoxelPath::ComputeDirect {
            select(&mut app, camera, actor, 1.);
            check_tip(&capture_draws(&mut app, camera, 1), 144, 112, bone);
        }
    }
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn sweep_follows_the_posed_local_height_of_each_winning_point() {
    let (mut app, camera) = scene();
    let actor = arm(&mut app, LinearRgba::WHITE);
    wait_for_draws(&mut app, camera, 1);
    // Move the character without moving the sweep relative to the arm.
    app.world_mut()
        .get_mut::<Transform>(actor)
        .unwrap()
        .translation
        .y = -1.;
    let model = crate::plugin_tests::arm();
    let sweep = |progress| VoxelSurfaceOpacity {
        character: actor,
        fade: SurfaceFade::Sweep {
            progress,
            bottom: 0.,
            top: 4.,
            width: 4.,
            padding: 1.,
        },
    };
    for (time, bent) in [(0., false), (1., true)] {
        app.world_mut()
            .get_mut::<AnimationPlayer>(actor)
            .unwrap()
            .time = time;
        let samples = select(&mut app, camera, actor, 1.);
        let opaque = capture_draws(&mut app, camera, 1);
        let mut render = |progress| {
            app.world_mut().entity_mut(camera).insert(sweep(progress));
            app.update();
            capture_draws(&mut app, camera, 1)
        };
        assert!(render(0.).iter().all(|&v| v == 0));
        assert_eq!(render(1.), opaque);
        let half = render(0.5);
        let mut tip = false;
        let mut outline = false;
        for (pixel, lanes) in half.as_chunks::<4>().0.iter().zip(&samples) {
            let mut alpha = 0.;
            for lane in lanes {
                if lane.owner == 0 {
                    continue;
                }
                let point = &model.points[((lane.owner - 1) / 2) as usize];
                let rest = point.position.as_ivec3().y;
                // At t=1 the upper stick is horizontal, with both points at Y=2.
                let y = if bent && point.bone_index == 1 {
                    2
                } else {
                    rest
                };
                tip |= rest == 4;
                outline |= lane.owner % 2 == 0 && y == 2;
                // At halfway the band spans Y=0..4. These are smoothstep values.
                alpha += [1., 0.84375, 0.5, 0.15625, 0.][usize::try_from(y).unwrap()];
            }
            assert!((f32::from(pixel[3]) - alpha * 255. / 4.).abs() <= 1.);
        }
        assert!(tip && outline);
    }
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn surface_combines_authored_and_outline_alpha_only_once() {
    let (mut app, camera) = scene();
    let actor = arm(&mut app, LinearRgba::new(1., 0., 0., 192. / 255.));
    wait_for_draws(&mut app, camera, 1);
    let draw = app.world().get::<Children>(actor).unwrap()[0];
    app.world_mut()
        .get_mut::<SkinnedUniforms>(draw)
        .unwrap()
        .outline_color = Vec4::new(0., 1., 0., 128. / 255.);
    let samples = select(&mut app, camera, actor, 0.5);
    let pixels = capture_draws(&mut app, camera, 1);
    // Linear 96/255 and 48/255 encode to sRGB 165 and 120.
    check_pixel(&pixels, CENTRE, [165, 0, 0, 96]);
    let outline = samples
        .iter()
        .position(|p| p.iter().all(|s| s.owner != 0 && s.owner % 2 == 0))
        .unwrap();
    check_pixel(&pixels, outline, [0, 120, 0, 48]);
    // A resolve in encoded sRGB can pass both solid checks above. Verify
    // partially covered edges and pixels shared by main and outline too.
    let mut mixed = 0;
    for (i, pixel) in samples.iter().enumerate() {
        let mut red = 0.;
        let mut green = 0.;
        for s in pixel {
            if s.owner % 2 == 1 {
                red += 96. / (255. * 4.);
            } else if s.owner != 0 {
                green += 48. / (255. * 4.);
            }
        }
        if pixel.iter().any(|s| s.owner != pixel[0].owner) {
            mixed += 1;
            let expected = LinearRgba::new(red, green, 0., red + green);
            check_pixel(&pixels, i, Srgba::from(expected).to_u8_array());
        }
    }
    assert!(mixed > 0);
    assert!(
        scene_depth(&app, camera)
            .iter()
            .flatten()
            .all(|z| z.to_bits() == 0)
    );

    select(&mut app, camera, actor, 0.);
    let zero = capture_draws(&mut app, camera, 1);
    *app.world_mut().get_mut::<Visibility>(actor).unwrap() = Visibility::Hidden;
    app.update();
    let absent = capture_draws(&mut app, camera, 0);
    assert_eq!(zero.iter().zip(&absent).position(|(a, b)| a != b), None);
}

#[test]
#[ignore = "requires a 4x MSAA graphics adapter"]
fn opaque_scene_wins_in_front_and_surface_wins_depth_ties() {
    let (mut app, camera) = scene();
    let other = arm(&mut app, LinearRgba::BLUE);
    let actor = arm(&mut app, LinearRgba::RED);
    wait_for_draws(&mut app, camera, 2);
    // The same geometry and pose produce an exact tie at z = 0.
    for (z, expected) in [
        (-2., [188, 0, 188, 255]),
        (0., [188, 0, 188, 255]),
        (2., [0, 0, 255, 255]),
    ] {
        app.world_mut()
            .get_mut::<Transform>(other)
            .unwrap()
            .translation
            .z = z;
        select(&mut app, camera, actor, 0.);
        let zero = capture_draws(&mut app, camera, 2);
        check_pixel(&zero, CENTRE, [0, 0, 255, 255]);
        let before = scene_depth(&app, camera);
        assert!(
            before[CENTRE]
                .iter()
                .all(|d| (d - 0.1 / (11. - z)).abs() < 1e-7)
        );
        select(&mut app, camera, actor, 0.5);
        let half = capture_draws(&mut app, camera, 2);
        check_pixel(&half, CENTRE, expected);
        let after = scene_depth(&app, camera);
        assert_eq!(
            before
                .iter()
                .zip(&after)
                .position(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits)),
            None
        );
    }
}
