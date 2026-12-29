//! Exercise transitions between sparse and dense storage on one GPU output.
use super::*;

#[test]
#[ignore = "supervised serial dense and tiled transitions"]
fn shared_output_replay() {
    let label = supervised_case();
    assert_eq!(label, "shared-output");
    let (mut app, camera) = scenario(Workload::Layers);
    supervision::admit(&mut app, &label).unwrap();
    resize_view(&mut app, camera, SMALL);
    let trial = ComparisonPipelines::new(&app, SMALL);
    let pipes = &trial.control;
    assert!(Arc::ptr_eq(&pipes.dense.trial, &pipes.tiled.trial));
    let fades = pose(&mut app, Workload::Layers, 0);
    let blank = [SurfaceFade::Uniform(0.); 2];
    let zero = blake3::hash(&vec![0; usize::try_from(pipes.output().size()).unwrap()]);
    let mut reference = None;
    for format in [PREFERRED, WinnerFormat::Shaded] {
        let mut tiled = APPROVED.pool(&mut app, format);
        let first = trial.render(&app, &mut tiled, &fades, true, None).unwrap();
        assert!(first.tiles.is_some());
        let hash = first.hash.unwrap();
        assert_ne!(hash, zero);
        assert_eq!(*reference.get_or_insert(hash), hash);
        drop(tiled);

        // One tile fits, but neither replay can reserve the entire pair.
        // No new result escapes and the last completed overlay is untouched.
        let limited = Variant {
            winners: 1,
            ..APPROVED
        };
        let mut denied = limited.pool(&mut app, format);
        assert!(matches!(
            trial.render(&app, &mut denied, &blank, true, None),
            Err(FrameError::Refused { .. })
        ));
        assert_eq!(denied.retries, 1);
        drop(denied);
        let world = app.sub_app(RenderApp).world();
        assert_eq!(
            stream::overlay(
                pipes.reader(world),
                world,
                pipes.output(),
                SMALL,
                None,
                None
            ),
            hash
        );

        let mut dense = APPROVED.pool(&mut app, format);
        dense.recovery = Recovery::DenseOnly;
        let cleared = trial.render(&app, &mut dense, &blank, true, None).unwrap();
        assert_eq!(dense.retries, 1);
        assert!(cleared.tiles.is_none());
        assert_eq!(cleared.hash, Some(zero));
        drop(dense);

        let mut next = APPROVED.pool(&mut app, format);
        let restored = trial.render(&app, &mut next, &fades, true, None).unwrap();
        assert!(restored.tiles.is_some());
        assert_eq!(restored.hash, Some(hash));
        eprintln!("shared_output,{},{hash}", format.stride());
    }
    driver::summary(&mut app, &label).unwrap();
}
