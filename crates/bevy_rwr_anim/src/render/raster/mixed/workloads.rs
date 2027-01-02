//! Supervised steady-state comparison. Keep screenshot readbacks outside timing.
use super::*;
use crate::render::{
    skinning::SkinningScratch,
    test_support::scene::{running_cowboy, spawn_actor},
};

#[test]
#[ignore = "supervised paired cloud views"]
fn paired_views() {
    let request = match std::env::var("RWR_VIEW_PROFILE").unwrap().as_str() {
        "high" => crate::VoxelRenderPreferences::compacted(),
        "ultra" | "medium" => {
            crate::VoxelRenderPreferences::new(VoxelPath::ComputeDirect, default())
        }
        other => panic!("unexpected profile {other}"),
    };
    run_with(request, compare_views);
}

fn camera(app: &mut App, order: isize, profile: &str) -> Entity {
    let cam = camera_on(
        app,
        order,
        viewport(0, 0, SIDE, SIDE),
        Vec3::Z * 100.,
        UVec2::splat(SIDE),
    );
    let mut entity = app.world_mut().entity_mut(cam);
    entity.insert((Hdr, DebandDither::Disabled));
    if profile == "high" {
        entity.insert(crate::VoxelStandardCamera);
    }
    if profile == "ultra" {
        entity.insert(VoxelRasterCamera);
    }
    cam
}

fn slab(app: &mut App, z: f32, colour: u32) -> Entity {
    let device = app.world().resource::<RenderDevice>().clone();
    let points = (-16..16)
        .flat_map(|y: i16| {
            (-16..16).map(move |x: i16| PositionColour {
                position: [f32::from(x), f32::from(y), 0.],
                colour,
            })
        })
        .collect();
    let draw = app
        .world_mut()
        .resource_scope(|w, mut pool: Mut<Geometry>| {
            pool.allocate(
                &device,
                &mut w.resource_mut::<Assets<ShaderBuffer>>(),
                points,
            )
            .unwrap()
        });
    app.world_mut()
        .spawn((
            draw,
            Transform::from_xyz(0., 0., z),
            SkinnedUniforms {
                point_size: 1.2,
                ..default()
            },
            Aabb::from_min_max(Vec3::splat(-17.), Vec3::splat(17.)),
        ))
        .id()
}

fn sample(app: &mut App, profile: &str, cams: &[Entity], count: usize, label: &str) -> Vec<u8> {
    let ready = |a: &App| {
        let status = a.world().resource::<VoxelRenderStatus>();
        cams.iter().all(|&cam| match profile {
            "ultra" => status.raster(cam).is_some_and(|r| {
                r.matches_request() && r.composed == u32::try_from(count).unwrap()
            }),
            // High has one indirect remap. Two live cameras must fall back together.
            "high" if cams.len() > 1 => status.view(cam).is_some_and(|v| {
                v.submitted() == count && v.compacted == 0 && !status.standard(cam)
            }),
            _ => status.view(cam).is_some_and(|v| {
                v.matches_request()
                    && v.expected == count
                    && (profile != "high"
                        || v.compacted == u32::try_from(count).unwrap() && status.standard(cam))
            }),
        })
    };
    update_until(app, ready);
    let device = app.world().resource::<RenderDevice>().clone();
    let mut times = Vec::new();
    for i in 0..35 {
        let start = std::time::Instant::now();
        app.update();
        device.poll(gpu_benchmark::readback_wait()).unwrap();
        if i >= 4 {
            times.push(start.elapsed().as_micros());
        }
        assert!(ready(app), "{label}");
    }
    times.sort_unstable();
    let world = app.sub_app(RenderApp).world();
    let centres = world
        .resource::<SkinningScratch>()
        .posed_centres()
        .map_or(0, |(buffer, _)| buffer.size());
    let private: u64 = cams
        .iter()
        .filter_map(|&cam| world.resource::<Views>().states.get(&render_id(app, cam)))
        .flat_map(|v| &v.passes)
        .map(|p| p.reservation.private)
        .sum();
    let allocated = device
        .wgpu_device()
        .generate_allocator_report()
        .unwrap()
        .total_allocated_bytes;
    eprintln!(
        "{profile} {label} median_us={} centres={centres} private={private} allocated={allocated}",
        times[15]
    );
    screenshot(app, cams[0])
}

fn compare_views(app: &mut App) {
    let profile = std::env::var("RWR_VIEW_PROFILE").unwrap();
    let cam = camera(app, 0, &profile);
    let front = slab(app, 35., 0xff00_ff00);
    let single = sample(app, &profile, &[cam], 1, "single");
    assert!(
        single
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] == [0, 255, 0])
    );
    slab(app, -35., 0xff00_00ff);
    let covered = sample(app, &profile, &[cam], 2, "covered");
    assert!(single == covered);
    let clouds = app.sub_app(RenderApp).world().resource::<fixed::Clouds>();
    let mut points = clouds.ready.values().map(|c| &c.points);
    let (a, b) = (points.next().unwrap(), points.next().unwrap());
    assert_eq!(a.id(), b.id());
    assert_ne!(a.point_offset(), b.point_offset());
    app.world_mut()
        .get_mut::<Transform>(front)
        .unwrap()
        .translation
        .x = 24.;
    let (model, clip) = running_cowboy();
    spawn_actor(app, model, clip, 0.2);
    let mixed = sample(app, &profile, &[cam], 3, "mixed");
    assert!(mixed != covered);
    let second = camera(app, 1, &profile);
    let pair = sample(app, &profile, &[cam, second], 3, "pair");
    assert!(pair == screenshot(app, second));
    if profile != "high" {
        assert!(mixed == pair);
    }
    app.world_mut().despawn(second);
    assert!(mixed == sample(app, &profile, &[cam], 3, "restored"));
}
