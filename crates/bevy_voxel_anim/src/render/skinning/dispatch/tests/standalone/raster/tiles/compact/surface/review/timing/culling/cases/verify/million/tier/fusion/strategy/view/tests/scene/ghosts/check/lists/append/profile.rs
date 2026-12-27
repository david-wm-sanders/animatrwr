//! Keep projected rectangles resident and verify the lists outside the clock.
//! A known overflow replays both kernels back to back. This gives the GPU
//! cost of discarded work plus retry, excluding the host decision and stalls.
use super::*;

fn samples(grid: UVec2, case: &str) -> Vec<URect> {
    let centre = grid.x / 2;
    let panel = URect::new(centre - 1, 0, centre + 1, grid.y);
    let cloud = URect {
        min: grid / 4,
        max: grid * 3 / 4,
    };
    let full = URect {
        min: UVec2::ZERO,
        max: grid,
    };
    match case {
        "sparse" => vec![
            URect::new(1, 1, 3, 5),
            URect::new(1, 1, 3, 5),
            URect::new(6, 5, 10, 10),
        ],
        "crossing" => vec![panel, panel, cloud],
        "full" => vec![full, full, cloud],
        // Equal visits and workgroups. Only the destinations change.
        "spread" | "hot" => (0..32)
            .map(|i| {
                let x = if case == "spread" { i % 8 * 8 } else { 0 };
                let y = if case == "spread" { i / 8 * 8 } else { 0 };
                URect::new(x, y, x + 8, y + 8)
            })
            .chain([URect::new(80, 40, 88, 48)])
            .collect(),
        _ => unreachable!(),
    }
}

fn check(
    replay: &timing::Replay,
    gpu: &RenderResources,
    slots: u32,
    columns: u32,
    expected: &TileLists,
    overflow: bool,
) {
    let lists = if overflow {
        assert_eq!(flat::words(gpu, &replay.status[1]), [2]);
        read_lists(replay, gpu, columns).unwrap()
    } else {
        read_append(replay, gpu, columns, slots).unwrap()
    };
    assert_eq!(&lists, expected);
}

fn compare(app: &mut App, append: &Append, case: &str, grid: UVec2) {
    let gpu = &append.compact.renderer.gpu;
    let name = format!("{case}-{}x{}", grid.x, grid.y);
    let spans = samples(grid, case);
    let total = references(&spans).unwrap();
    let expected = append.compact.build(grid, &spans, total).unwrap();
    let baseline = append.compact.prepare(grid, &spans, total).unwrap();
    let mut trials = Vec::new();
    for slots in SLOTS {
        let (lists, overflow) = append.build(grid, &spans, slots).unwrap();
        assert_eq!(lists, expected);
        let mut trial = append.prepare(grid, &spans, slots).unwrap();
        let entries = grid.element_product() * slots;
        eprintln!(
            "append,{name},{slots},{total},{entries},{},{overflow}",
            trial.bytes
        );
        if overflow {
            let retry = append.compact.prepare(grid, &spans, total).unwrap();
            trial.steps.extend(retry.steps);
            trial.labels.extend(retry.labels);
            trial.calls += retry.calls;
            trial.bytes += retry.bytes;
            trial.outputs = retry.outputs;
            trial.status.insert(0, retry.status[0].clone());
        }
        trials.push((format!("k{slots}"), trial, overflow));
    }
    // A/A, then forward and reverse orders with the same buffers.
    let mut cases = vec![("compact", std::slice::from_ref(&baseline))];
    cases.extend(
        trials
            .iter()
            .map(|(label, replay, _)| (label.as_str(), std::slice::from_ref(replay))),
    );
    cases.extend_from_within(..);
    let mid = cases.len() / 2;
    cases[mid..].reverse();
    timing::measure(app, gpu, &name, &cases);
    assert_eq!(read_lists(&baseline, gpu, grid.x).unwrap(), expected);
    for (slots, (_, trial, overflow)) in SLOTS.into_iter().zip(trials) {
        check(&trial, gpu, slots, grid.x, &expected, overflow);
    }
}

#[test]
#[ignore = "Requires the supervised GPU harness and timestamp queries"]
fn profile_bevy_append() {
    configured_case(setup, |app| {
        let append = Append::new(
            &app.sub_app(RenderApp)
                .world()
                .resource::<Host>()
                .pipes
                .renderer,
        );
        for grid in [UVec2::new(120, 68), UVec2::new(240, 135)] {
            for scene in ["sparse", "crossing", "full", "spread", "hot"] {
                compare(app, &append, scene, grid);
            }
        }
    });
}
