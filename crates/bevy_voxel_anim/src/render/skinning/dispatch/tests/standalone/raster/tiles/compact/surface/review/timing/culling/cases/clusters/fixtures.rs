use super::*;

fn camera(pos: Vec3, n: usize) -> View {
    View::new(
        Camera::new(UVec2::splat(320), pos, Vec3::Z * 22.),
        vec![true; n],
    )
}

fn scene<'a>(draws: &'a [Instance], points: &[VoxelPoint], views: Vec<View>) -> Scene<'a> {
    let actors = draws
        .iter()
        .map(|d| Character::posed(d, &BoneBounds::new(&points[d.points.clone()])))
        .collect();
    Scene::new(draws, actors, views)
}

// Scatter each bone's IDs. Equal-depth red and blue points at opposite
// ends of the sequence must keep the original winner across clusters.
fn synthetic() -> (Vec<VoxelPoint>, [Instance; 2]) {
    let point = |x, y, z, bone, color| VoxelPoint {
        position: VoxelPosition::new(x, y, z).unwrap(),
        bone_index: bone,
        color,
    };
    let start = 65_535 - 2;
    let mut points = vec![point(0, 0, 0, 0, LinearRgba::RED); start];
    for i in 0..513 {
        let x = if i == 0 || i == 512 {
            0
        } else {
            (i * 17) % 101 - 50
        };
        points.push(point(
            x,
            0,
            0,
            0,
            if i == 512 {
                LinearRgba::BLUE
            } else {
                LinearRgba::RED
            },
        ));
    }
    for y in -64..=64 {
        points.push(point(1, y, 0, 1, LinearRgba::GREEN));
    }
    let a = Instance::new(start..points.len());
    let mut b = a.clone();
    b.world = Mat4::from_translation(Vec3::Y * 4.);
    b.pose[0] = Mat4::from_translation(Vec3::X * 40.);
    (points, [a, b])
}

#[test]
fn shared_ranges_keep_local_ids_and_reject_oversized_lists() {
    let (points, draws) = synthetic();
    let scene = scene(&draws, &points, vec![camera(Vec3::ZERO, 2)]);
    for width in WIDTHS {
        for spatial in [false, true] {
            let layout = Layout::new(&points, &draws, width, spatial);
            let n = 513_usize.div_ceil(width) + 129_usize.div_ceil(width);
            assert_eq!(layout.spans.len(), n);
            let mut indices = layout.ids.clone();
            indices.sort_unstable();
            assert_eq!(indices, (0..642).collect::<Vec<_>>());
            assert_eq!(layout.spans.iter().filter(|s| s[1] == 1).count(), 2);
            let build = |limit| Work::new(&scene, &layout, Method::All, limit);
            assert!(build(2 * n - 1).is_none());
            let jobs = build(2 * n).unwrap();
            assert_eq!(jobs.skin, count(2 * n));
            assert_eq!(jobs.points, [1284, 1284]);
            assert_eq!(jobs.jobs[0], [0, 0]);
            assert_eq!(jobs.jobs[n], [0, 1]);

            let masked = Work::new(&scene, &layout, Method::Mask, 2 * n).unwrap();
            let compact = Work::new(&scene, &layout, Method::List, 2 * n).unwrap();
            let kept: Vec<_> = masked
                .jobs
                .iter()
                .enumerate()
                .filter(|(i, _)| masked.mask[i / 32] & (1 << (i % 32)) != 0)
                .map(|(_, job)| *job)
                .collect();
            assert_eq!(kept, compact.jobs);
            assert_eq!(masked.points, compact.points);
            if spatial {
                assert!(compact.skin < jobs.skin);
            }
        }
    }
}

#[test]
#[ignore = "supervised Stage 7C GPU replay with vanilla assets and Stage 1 draw CSVs"]
fn verify_cluster_culling() {
    profile(|app, pipes| {
        let pilot = std::env::var_os("RWR_RASTER_PILOT").is_some();
        let kernels = WIDTHS.map(|width| Kernels::new(&pipes.renderer.gpu, width));
        let mut check = |name: &str,
                         points: &[VoxelPoint],
                         draws: &[Instance],
                         views: Vec<View>,
                         require_all: bool| {
            let scratch = Scratch::new(&pipes.renderer, points, draws, views.len());
            let scene = scene(draws, points, views);
            Trial {
                pipes,
                scene,
                scratch,
            }
            .run(app, points, name, &kernels, require_all && !pilot);
        };
        let (points, pair) = synthetic();
        check(
            "shared",
            &points,
            &pair,
            vec![camera(Vec3::ZERO, 2), camera(Vec3::X * 42., 2)],
            false,
        );
        check(
            "empty",
            &points,
            &pair,
            vec![camera(Vec3::X * 200., 2)],
            false,
        );
        let dir = PathBuf::from(std::env::var_os("RWR_DIR").unwrap())
            .join("media/packages/vanilla/models");
        let read = |file| std::fs::read_to_string(dir.join(file)).unwrap();
        let model = parse_voxel_model(&read("soldier_cowboy_pink.xml")).unwrap();
        let anim = parse_animation_asset(&read("soldier_animations.xml")).unwrap();
        let running = [pose(
            &model,
            &anim.clips[anim.name_to_index["running"]],
            0.35,
            Vec3::ZERO,
        )];
        let close = |at, depth| {
            View::new(
                Camera::new(UVec2::splat(320), at, Vec3::Z * depth),
                vec![true],
            )
        };
        check(
            "torso",
            &model.points,
            &running,
            vec![close(Vec3::new(0., 31., 4.), 11.)],
            true,
        );
        check(
            "boots",
            &model.points,
            &running,
            vec![close(Vec3::Y * 6., 26.)],
            true,
        );
        if pilot {
            return;
        }
        grid::visit(|name, _, _, points, draws| {
            if name != "full-main" {
                return;
            }
            let view = |cam| grid_view(cam, draws.len());
            for (label, scale) in [("full", 1.), ("partial", 0.3)] {
                check(label, points, draws, vec![view(grid::camera(scale))], true);
            }
            let pair = [-490., 490.].map(|x| view(Transform::from_xyz(x, 45., 40.)));
            check("disjoint", points, draws, Vec::from(pair), true);
        });
    });
}
