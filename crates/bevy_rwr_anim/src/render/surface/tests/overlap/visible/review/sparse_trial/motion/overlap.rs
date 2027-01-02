//! Stage 5C. Check complete recovery and explicit rejection on the same view.
use super::*;

const COUNT: usize = 32;

#[test]
#[ignore = "requires supervision, High and a linear 4x MSAA camera"]
fn stacked_clouds() {
    let label = supervised_case();
    assert_eq!(label, "stacked");
    let mut app = setup(Path::Trial, false);
    let camera = camera(&mut app, Transform::from_xyz(0., 1., 12.));
    app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    let clips = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::clips());
    let model = app
        .world_mut()
        .resource_mut::<Assets<_>>()
        .add(crate::plugin_tests::arm());
    for _ in 0..COUNT {
        owners::spawn(&mut app, model.clone(), clips.clone(), "swing", 0.);
    }
    ready(&mut app, Path::Trial, camera, COUNT);
    supervision::admit(&mut app, &label).unwrap();
    let mut view = ViewPool::new(&app, 8);
    let capacity = calibrate(&mut app, 8);
    let mut tiled = fixture(&app, Scan::Masked16, Some((8, capacity)));
    tiled.scissor = Some(tiled.layout.bounds());
    tiled.fades.fill(SurfaceFade::Uniform(1. / 32.));
    let stack = capture(&mut app, camera, tiled, false);
    assert_eq!(stack.layout.pages.len(), COUNT);
    check_alpha(&mut app, camera, &stack);
    drop(stack);

    // Force a reservation failure with one slot. No partial image may escape
    // even when a dense retry would exceed the 512 MiB limit. Check the
    // projected size before attempting any allocation.
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 3.;
    view.resize(&mut app, camera, UVec2::splat(513));
    supervision::admit(&mut app, &label).unwrap();
    let world = app.sub_app(RenderApp).world();
    let route = world.resource::<Route>();
    let layout = route
        .try_layout(
            app.world(),
            world,
            world.get::<ExtractedView>(route.view).unwrap(),
            WinnerFormat::Shaded,
            u64::MAX,
        )
        .unwrap();
    assert_eq!(layout.pages.len(), COUNT);
    assert!(layout.bytes > view.budget.recovery_bytes(layout.size));
    assert!(matches!(
        view.render(&mut app, camera, Scan::Full),
        Err(FrameError::Refused { .. })
    ));
    assert_eq!(view.retries, 1);
    assert!(view.retained.is_none());

    // At a smaller size, compare rejection and the old dense-only control
    // with the new sparse replay and a subsequent reuse on the same pose.
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 12.;
    view.resize(&mut app, camera, UVec2::splat(SIZE));
    supervision::admit(&mut app, &label).unwrap();
    // No manual reset between the refused frame and this smaller pose.
    assert_eq!(view.requested, 1);
    let (recovered, used) = view.render(&mut app, camera, Scan::Full).unwrap();
    assert!(view.retained.is_some());
    assert_eq!(view.retries, 2);
    let (next, count) = view.render(&mut app, camera, Scan::Full).unwrap();
    assert_eq!(view.retries, 2);
    assert_eq!(count, used);
    identical(&recovered, &next);

    view.requested = 1;
    view.recovery = Recovery::Reject;
    assert!(matches!(
        view.render(&mut app, camera, Scan::Full),
        Err(FrameError::Overflow(_))
    ));
    assert_eq!(view.retries, 2);
    view.recovery = Recovery::DenseOnly;
    let (retry, needed) = view.render(&mut app, camera, Scan::Full).unwrap();
    assert_eq!(view.retries, 3);
    assert!(view.retained.is_none());
    assert_eq!(used, needed);
    identical(&retry, &recovered);
    eprintln!(
        "stack_recovery,tiles={used},hash={}",
        blake3::hash(&recovered)
    );
    driver::summary(&mut app, &label).unwrap();
}

// Compare all packed channels to their full-precision neighbours. The
// independent centre check must still distinguish 32 surfaces from 31.
fn check_alpha(app: &mut App, camera: Entity, stack: &Evidence) {
    let mut dense = Fixed::with_storage(app, true, OutputLayout::Compact, None);
    dense.gather = Gather::Batched;
    dense.fades.fill(SurfaceFade::Uniform(1. / 32.));
    let reference = capture(app, camera, dense, false);
    let full: &[[u32; 4]] = bytemuck::cast_slice(&reference.overlay);
    let halves: &[[u16; 4]] = bytemuck::cast_slice(&stack.overlay);
    let packed: Vec<_> = halves
        .iter()
        .map(|lane| lane.map(|v| half::f16::from_bits(v).to_f32().to_bits()))
        .collect();
    output::inspect_packing(full, &packed);
    let expected = 1. - (31_f32 / 32.).powi(i32::try_from(COUNT).unwrap());
    let first = 4 * (SIZE * SIZE / 2 + SIZE / 2) as usize;
    for sample in &full[first..first + 4] {
        assert!((f32::from_bits(sample[3]) - expected).abs() < 1e-6);
    }
    eprintln!(
        "stack,instances={COUNT},alpha={},packed={}",
        f32::from_bits(full[first][3]),
        f32::from_bits(packed[first][3])
    );
}
