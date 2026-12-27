//! Plan 25, 9.4D. Measure the actual CPU lists used for the mixed draw.
//! The 256-square pilot retains its original one-tile dispatch granularity.
use super::*;
use bevy_msaa_oit::experimental::{BinCounts, CpuProfile};

#[derive(Clone, Copy, Debug)]
pub(super) enum Case {
    Sparse,
    Crossing,
    Edge,
    Tilted,
    Full,
}

impl Case {
    pub(super) fn apply(self, app: &mut App, cam: Entity, glass: Entity) {
        let (distance, shift, width, height, x, angle) = match self {
            Self::Sparse => (45., 0., 2., 5., 6., 0.),
            Self::Crossing => (12., 0., 1., 100., 0., 0.),
            Self::Edge => (20., 7.5, 1., 100., 0., 0.),
            Self::Tilted => (12., 0., 100., 100., 0., 80.),
            Self::Full => (12., 0., 100., 100., 0., 0.),
        };
        change(app, cam).positions = [Vec3::new(shift, 0., 2.), Vec3::new(shift, 0., -2.)];
        app.world_mut().entity_mut(cam).insert(eye(distance));
        let panel = Transform::from_xyz(x, 1., 0.)
            .with_rotation(Quat::from_rotation_y(f32::to_radians(angle)))
            .with_scale(Vec3::new(width / 100., height / 100., 1.));
        app.world_mut().entity_mut(glass).insert(panel);
    }
}

fn profile(app: &App) -> &CpuProfile {
    app.sub_app(RenderApp).world().resource::<CpuProfile>()
}

fn capture(app: &mut App, cam: Entity) -> (Vec<u8>, BinCounts) {
    app.update();
    let image = screenshot(app, cam);
    assert!(ghosts(app, cam).mixed.load(Ordering::Relaxed));
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        Some(Ok(()))
    );
    let counts = profile(app).last_bins().unwrap();
    assert!(counts.references >= counts.mesh && counts.mesh > 0 && counts.mesh <= counts.scheduled);
    assert!(counts.scheduled <= 256);
    (image, counts)
}

const SAMPLES: usize = 32;

fn measure(app: &mut App, cam: Entity, case: Case, block: usize, bounded: bool) {
    change(app, cam).bounded = bounded;
    for _ in 0..6 {
        app.update();
    }
    profile(app).take();
    let start = gpu_benchmark::completed(app);
    for _ in 0..SAMPLES {
        app.update();
    }
    assert_eq!(
        gpu_benchmark::completed(app) - start,
        u32::try_from(SAMPLES).unwrap()
    );
    assert_eq!(
        app.world().resource::<MsaaOitDiagnostics>().rendered(cam),
        Some(Ok(()))
    );
    assert!(ghosts(app, cam).mixed.load(Ordering::Relaxed));
    let rows = profile(app).take();
    let columns = [
        "cpu_project_bins",
        "cpu_include_clouds",
        "cpu_batch_plan",
        "cpu_encode",
    ];
    let times = columns.map(|stage| {
        let values: Vec<_> = rows
            .iter()
            .filter_map(|&(name, ms)| (name == stage).then_some(ms * 1000.))
            .collect();
        assert_eq!(values.len(), SAMPLES);
        values
    });
    let bounds: Vec<_> = rows
        .iter()
        .filter_map(|&(name, ms)| (name == "cpu_project_cloud").then_some(ms * 1000.))
        .collect();
    assert_eq!(bounds.len(), if bounded { 2 * SAMPLES } else { 0 });
    for frame in 0..SAMPLES {
        let projection = if bounded {
            bounds[2 * frame] + bounds[2 * frame + 1]
        } else {
            0.
        };
        let [project, include, plan, encode] = times.each_ref().map(|v| v[frame]);
        eprintln!(
            "bins_us,{case:?},{block},{bounded},{project:.4},{include:.4},{plan:.4},{encode:.4},{projection:.4}"
        );
    }
}

fn exercise(app: &mut App) {
    let cam = camera_pair(app);
    check_cases(app, cam, true);
}

pub(super) fn check_cases(app: &mut App, cam: Entity, timed: bool) {
    let glass = pane(app, Transform::IDENTITY, AlphaMode::Blend);
    wait_mixed(app, cam);
    app.sub_app_mut(RenderApp).init_resource::<CpuProfile>();
    // The front arm's padded box crosses the near plane. Even a tiny
    // participating mesh must leave the entire view eligible for resolve.
    Case::Sparse.apply(app, cam, glass);
    app.world_mut().entity_mut(cam).insert(eye(3.75));
    app.world_mut()
        .entity_mut(glass)
        .insert(Transform::from_xyz(0., 1., 0.).with_scale(Vec3::splat(0.005)));
    let (near, counts) = capture(app, cam);
    assert!(counts.mesh < 256);
    assert_eq!(counts.scheduled, 256);
    change(app, cam).bounded = false;
    assert!(near == capture(app, cam).0);
    for case in [
        Case::Sparse,
        Case::Crossing,
        Case::Edge,
        Case::Tilted,
        Case::Full,
    ] {
        case.apply(app, cam, glass);
        change(app, cam).bounded = false;
        let (full, control) = capture(app, cam);
        assert_eq!(control.scheduled, 256);
        change(app, cam).bounded = true;
        let (bounded, counts) = capture(app, cam);
        assert!(full == bounded, "image changed for {case:?}");
        assert_eq!(
            (control.mesh, control.references),
            (counts.mesh, counts.references)
        );
        if matches!(case, Case::Sparse | Case::Edge) {
            assert!(counts.scheduled < control.scheduled);
        }
        eprintln!("coverage,{case:?},{counts:?}");
        if timed {
            for (block, bounded) in [false, true, true, false].into_iter().enumerate() {
                measure(app, cam, case, block, bounded);
            }
        }
    }
    app.world_mut().despawn(glass);
}

#[test]
#[ignore = "Requires the supervised GPU harness"]
fn verify_bevy_bins() {
    configured_case(setup, exercise);
}
