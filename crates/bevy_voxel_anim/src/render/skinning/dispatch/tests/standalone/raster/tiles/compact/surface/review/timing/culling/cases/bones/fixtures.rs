use super::*;

// Keep default geometry and the real playback sampler. Only cameras and
// poses change. Repeating a pose in another view must not skin it twice.
fn close(target: Vec3, offset: Vec3) -> View {
    View::new(Camera::new(UVec2::splat(320), target, offset), vec![true])
}

fn fixtures(trial: &TrialB, app: &mut App, pilot: bool) {
    let point = VoxelPoint {
        position: VoxelPosition::new(0, 0, 0).unwrap(),
        bone_index: 0,
        color: LinearRgba::RED,
    };
    let mut edge = Instance::new(0..1);
    edge.world = Mat4::from_translation(Vec3::X * 5.81);
    trial.check(
        app,
        "outline",
        &[point],
        &[edge],
        vec![close(Vec3::ZERO, Vec3::Z * 12.)],
        false,
    );
    let dir =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let model =
        parse_voxel_model(&std::fs::read_to_string(dir.join("soldier_cowboy_pink.xml")).unwrap())
            .unwrap();
    let anim = parse_animation_asset(
        &std::fs::read_to_string(dir.join("soldier_animations.xml")).unwrap(),
    )
    .unwrap();
    let run = &anim.clips[anim.name_to_index["running"]];
    let salute = &anim.clips[anim.name_to_index["salute"]];
    let running = pose(&model, run, 0.35, Vec3::ZERO);
    let torso = || close(Vec3::new(0., 31., 4.), Vec3::Z * 11.);
    let full = || close(Vec3::Y * 29., Vec3::Z * 110.);
    let mut check = |name, actor: &Instance, views, timed| {
        trial.check(
            app,
            name,
            &model.points,
            std::slice::from_ref(actor),
            views,
            timed && !pilot,
        );
    };
    check("torso", &running, vec![torso()], true);
    check("second", &running, vec![torso(), full()], true);
    check("whole", &running, vec![full()], true);
    check(
        "empty",
        &running,
        vec![close(Vec3::X * 100., Vec3::Z * 40.)],
        false,
    );
    check(
        "raised",
        &pose(&model, salute, 0.91, Vec3::ZERO),
        vec![close(Vec3::new(-8., 54., 2.), Vec3::Z * 16.)],
        false,
    );
    check(
        "crossed",
        &pose(&model, run, 0.15, Vec3::ZERO),
        vec![close(Vec3::new(0., 30., 6.), Vec3::X * 28.)],
        false,
    );
    for (name, target) in [("hat", Vec3::new(1., 53., 10.)), ("boots", Vec3::Y * 6.)] {
        check(
            name,
            &running,
            vec![close(target, Vec3::Z * 26.)],
            name == "boots",
        );
    }
    check(
        "raised-wide",
        &pose(&model, salute, 0.91, Vec3::ZERO),
        vec![close(Vec3::new(-8., 54., 2.), Vec3::Z * 16.), full()],
        false,
    );
    let mut blended = crate::components::SkeletonData::default();
    crate::PoseSampler::default().update_bones_blended(
        &mut blended,
        crate::animation::sample(run, 0.35, true, false).unwrap(),
        crate::animation::sample(salute, 0.91, true, false).unwrap(),
        0.5,
        &model,
    );
    let mut custom = running.clone();
    custom.pose = blended.skin_matrices;
    check("blend", &custom, vec![torso()], false);
    custom.pose = [Mat4::IDENTITY; MAX_BONES];
    check("bypass", &custom, vec![torso()], false);
    custom.world = Mat4::from_scale(Vec3::new(1.7, 0.85, 1.2));
    check("scale", &custom, vec![torso()], false);
    custom.world.x_axis = Vec4::ZERO;
    check("invalid", &custom, vec![torso()], false);
}

#[test]
#[ignore = "supervised 7B GPU culling replay with vanilla assets and Stage 1 draw CSVs"]
fn profile_bone_culling() {
    profile(|app, pipes| {
        let trial = TrialB {
            pipes,
            k: Kernels::new(&pipes.renderer.gpu),
        };
        let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
        fixtures(&trial, app, pilot);
        if pilot {
            return;
        }
        grid::visit(|name, _, _, points, draws| {
            if name != "full-main" {
                return;
            }
            let view = |camera| grid_view(camera, draws.len());
            for (label, scale) in [("full", 1.), ("partial", 0.3)] {
                trial.check(
                    app,
                    label,
                    points,
                    draws,
                    vec![view(grid::camera(scale))],
                    true,
                );
            }
            let pair = [-490., 490.].map(|x| view(Transform::from_xyz(x, 45., 40.)));
            trial.check(app, "disjoint", points, draws, Vec::from(pair), true);
        });
    });
}
