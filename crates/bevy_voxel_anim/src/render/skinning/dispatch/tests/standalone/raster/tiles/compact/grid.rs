//! Replay the two signed-off Stage 1 main-layer draw orders. Consume only
//! the small CSVs, never regenerate the old captures to build this trial.
use super::*;
use bevy::camera::CameraProjection;
use bevy_rwr_assets::{parse_animation_asset, parse_voxel_model};
use std::path::PathBuf;

const TARGET: Vec3 = Vec3::new(0., 27.5, 0.);
const HD: UVec2 = UVec2::new(1920, 1080);

pub(super) fn camera(scale: f32) -> Transform {
    // 274 models on a 17 x 17 viewer grid, with 65 world units per cell.
    let distance = 17. * 65. * 0.5 * 3.5;
    let position = TARGET + Vec3::new(0.65, 0.8, 0.65) * (distance * scale);
    Transform::from_translation(position).looking_at(TARGET, Vec3::Y)
}

pub(super) fn axes() -> Coverage {
    let view = camera(1.);
    Coverage::Billboards {
        samples: 4,
        right: *view.right(),
        up: *view.up(),
    }
}

fn order(scene: &str) -> Vec<(String, usize)> {
    let root = PathBuf::from(std::env::var_os("RWR_GRID_FRAMES").unwrap());
    let csv = std::fs::read_to_string(root.join(scene).join("draws.csv")).unwrap();
    csv.lines()
        .skip(1)
        .map(|line| {
            let mut row = line.split(',').skip(2);
            let name = row.next().unwrap();
            assert!(
                name.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            );
            assert_eq!(row.next(), Some("0.35"));
            (name.to_owned(), row.next().unwrap().parse().unwrap())
        })
        .collect()
}

pub(super) fn frames(renderer: &mut Rasteriser) -> Vec<(&'static str, Frame)> {
    visit(|name, view, clip, points, draws| {
        renderer.coverage = Coverage::Billboards {
            samples: 4,
            right: *view.right(),
            up: *view.up(),
        };
        (name, renderer.prepare(HD, clip, &[points], draws))
    })
}

pub(super) fn visit<T>(
    run: impl FnMut(&'static str, Transform, Mat4, &[VoxelPoint], &[Instance]) -> T,
) -> Vec<T> {
    visit_with(|_, _, _| {}, run)
}

pub(super) fn visit_with<T>(
    mut inspect: impl FnMut(usize, &bevy_rwr_assets::VoxelModelAsset, &bevy_rwr_assets::AnimationClip),
    mut run: impl FnMut(&'static str, Transform, Mat4, &[VoxelPoint], &[Instance]) -> T,
) -> Vec<T> {
    let models =
        PathBuf::from(std::env::var_os("RWR_DIR").unwrap()).join("media/packages/vanilla/models");
    let read = |name: &str| std::fs::read_to_string(models.join(format!("{name}.xml"))).unwrap();
    let library = parse_animation_asset(&read("soldier_animations")).unwrap();
    let clip = &library.clips[library.name_to_index["running"]];
    let mut roster = order("full-main");
    roster.sort_by_cached_key(|(stem, _)| format!("{stem}.xml"));
    assert_eq!(roster.len(), 274);
    let mut points = Vec::new();
    let mut instances = std::collections::HashMap::new();
    for (index, (stem, n)) in roster.into_iter().enumerate() {
        let model = parse_voxel_model(&read(&stem)).unwrap();
        assert_eq!(model.points.len(), n);
        inspect(points.len(), &model, clip);
        let mut skeleton = crate::components::SkeletonData::default();
        crate::sample_paused_pose(&mut skeleton, &model, clip, 0.35);
        let mut draw = Instance::new(points.len()..points.len() + n);
        draw.pose = skeleton.skin_matrices;
        let index = u16::try_from(index).unwrap();
        let centre = |i: u16| (f32::from(i) - 8.) * 65.;
        draw.world = Mat4::from_translation(Vec3::new(centre(index % 17), 0., centre(index / 17)));
        points.extend_from_slice(&model.points);
        assert!(instances.insert(stem, draw).is_none());
    }
    let clip_from_view = PerspectiveProjection {
        fov: 45f32.to_radians(),
        near: 0.1,
        far: 7735.,
        aspect_ratio: 16. / 9.,
        ..default()
    }
    .get_clip_from_view();
    [
        ("full-main", 1., 274, 577_013),
        ("partial-main", 0.3, 211, 436_478),
    ]
    .into_iter()
    .map(|(name, scale, count, total)| {
        let draws: Vec<_> = order(name)
            .into_iter()
            .map(|(stem, n)| {
                let draw = &instances[&stem];
                assert_eq!(draw.points.len(), n);
                draw.clone()
            })
            .collect();
        assert_eq!(draws.len(), count);
        assert_eq!(draws.iter().map(|d| d.points.len()).sum::<usize>(), total);
        let view = camera(scale);
        run(
            name,
            view,
            clip_from_view * view.to_matrix().inverse(),
            &points,
            &draws,
        )
    })
    .collect()
}
