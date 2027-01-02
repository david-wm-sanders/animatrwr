//! Exercise the real camera, cached phase entries and published status.
use super::*;
use bevy::render::{render_asset::RenderAssets, storage::GpuShaderBuffer};

fn check_blocked(app: &mut App, cam: Entity, issue: crate::VoxelRenderIssue) {
    update_until(app, |a| {
        let status = a.world().resource::<VoxelRenderStatus>();
        !status.standard(cam)
            && status
                .view(cam)
                .is_some_and(|v| v.expected == 2 && v.submitted() == 0 && v.issue == Some(issue))
    });
    let frame = screenshot(app, cam);
    assert!(
        frame.as_chunks::<4>().0.iter().all(|p| p[..3] == [0; 3]),
        "a neighbour leaked into the rejected view"
    );
}

pub(super) fn recover(app: &mut App, cam: Entity, fixed: Entity, reference: &[u8]) {
    type Pages = RenderAssets<GpuShaderBuffer>;
    // Keep the lease, CPU data and phase alive while the resident page is unavailable.
    let entity = render_id(app, fixed);
    let render = app.sub_app_mut(RenderApp).world_mut();
    let id = render.resource::<fixed::Clouds>().ready[&entity]
        .points
        .id();
    let page = render.resource_mut::<Pages>().remove(id).unwrap();
    check_blocked(app, cam, crate::VoxelRenderIssue::Pending);
    app.sub_app_mut(RenderApp)
        .world_mut()
        .resource_mut::<Pages>()
        .insert(id, page);
    let restored = |app: &mut App| {
        update_until(app, |a| {
            a.world()
                .resource::<VoxelRenderStatus>()
                .view(cam)
                .is_some_and(|v| v.expected == 2 && v.matches_request())
        });
        assert!(screenshot(app, cam) == reference);
    };
    restored(app);
    // A static layout has no bone palette. Never interpret position bits as a bone.
    app.world_mut()
        .get_mut::<SkinnedUniforms>(fixed)
        .unwrap()
        .bone_color_mode = 1;
    check_blocked(app, cam, crate::VoxelRenderIssue::Incomplete);
    app.world_mut()
        .get_mut::<SkinnedUniforms>(fixed)
        .unwrap()
        .bone_color_mode = 0;
    restored(app);
    if app
        .world()
        .resource::<crate::VoxelRenderPreferences>()
        .path()
        == VoxelPath::ComputeDirect
    {
        ultra(app, cam, reference);
    }
}

fn ultra(app: &mut App, cam: Entity, reference: &[u8]) {
    let ready = |a: &App| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .is_some_and(|r| r.matches_request() && r.composed == 2)
    };
    let fallback = |app: &mut App, issue| {
        update_until(app, |a| {
            a.world()
                .resource::<VoxelRenderStatus>()
                .raster(cam)
                .is_some_and(|r| {
                    r.issue == Some(issue)
                        && !r.matches_request()
                        && r.billboards == 2
                        && r.composed == 0
                        && r.fallback == Some(VoxelPath::ComputeDirect)
                })
        });
        screenshot(app, cam)
    };
    app.world_mut().entity_mut(cam).insert(VoxelRasterCamera);
    update_until(app, ready);
    let baseline = screenshot(app, cam);
    app.insert_resource(VoxelRasterBudget(1));
    assert!(fallback(app, Issue::Budget) == reference);
    app.insert_resource(VoxelRasterBudget(256 << 20));
    app.world_mut().entity_mut(cam).insert(Msaa::Off);
    let single = fallback(app, Issue::Camera);
    app.world_mut()
        .entity_mut(cam)
        .remove::<VoxelRasterCamera>();
    update_until(app, |a| {
        a.world()
            .resource::<VoxelRenderStatus>()
            .raster(cam)
            .is_none()
    });
    assert!(single == screenshot(app, cam));
    app.world_mut()
        .entity_mut(cam)
        .insert((VoxelRasterCamera, Msaa::Sample4));
    let depth = app
        .world()
        .get::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages;
    app.world_mut()
        .get_mut::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages = TextureUsages::RENDER_ATTACHMENT.into();
    assert!(fallback(app, Issue::Camera) == reference);
    app.world_mut()
        .get_mut::<Camera3d>(cam)
        .unwrap()
        .depth_texture_usages = depth;
    update_until(app, ready);
    assert!(baseline == screenshot(app, cam));
}

#[test]
#[ignore = "supervised Standard hardware owner limits and full Classic fallback"]
fn owner_boundary() {
    run_with(crate::VoxelRenderPreferences::compacted(), |app| {
        let device = app.world().resource::<RenderDevice>().clone();
        let cam = camera_on(
            app,
            0,
            viewport(0, 0, SIDE, SIDE),
            Vec3::Z * 100.,
            UVec2::splat(SIDE),
        );
        app.world_mut().entity_mut(cam).insert((
            Hdr,
            DebandDither::Disabled,
            crate::VoxelStandardCamera,
        ));
        for count in [65_536, 65_537, 65_536] {
            let mut points = vec![
                PositionColour {
                    position: [500., 0., 0.],
                    colour: 0xff00_00ff
                };
                count
            ];
            // Only the last point is on screen. Truncation produces an empty view.
            points[count - 1] = PositionColour {
                position: [0.; 3],
                colour: 0xff00_ff00,
            };
            let bundle = app
                .world_mut()
                .resource_scope(|world, mut pool: Mut<Geometry>| {
                    pool.allocate(
                        &device,
                        &mut world.resource_mut::<Assets<ShaderBuffer>>(),
                        points.into_boxed_slice(),
                    )
                    .unwrap()
                });
            let actor = app
                .world_mut()
                .spawn((
                    bundle,
                    SkinnedUniforms {
                        point_size: 4.,
                        ..default()
                    },
                    Aabb::from_min_max(Vec3::splat(-2.), Vec3::new(502., 2., 2.)),
                ))
                .id();
            let supported = count == 65_536;
            update_until(app, |a| {
                let status = a.world().resource::<VoxelRenderStatus>();
                status.standard(cam) == supported
                    && status.view(cam).is_some_and(|v| {
                        v.expected == 1 && v.indirect == 1 && v.compacted == u32::from(supported)
                    })
            });
            let pixels = screenshot(app, cam);
            assert_eq!(pixels.as_chunks::<4>().0[128 * 256 + 128][..3], [0, 255, 0]);
            app.world_mut().despawn(actor);
            update_until(app, |a| {
                a.world()
                    .resource::<VoxelRenderStatus>()
                    .view(cam)
                    .is_some_and(|v| v.expected == 0)
            });
        }
    });
}
