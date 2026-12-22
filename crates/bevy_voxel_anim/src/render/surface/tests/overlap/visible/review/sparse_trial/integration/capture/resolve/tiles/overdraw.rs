//! Transparent mesh depth complexity at a fixed projected footprint.
//! Repeat the same six disjoint rectangles once per layer. The single-layer
//! case matches the previous green pane for a direct image hash comparison.
use super::*;
pub(super) mod masks;
pub(super) mod records;

const LAYERS: [(f32, Vec3); 8] = [
    (0.020, Vec3::Y),
    (0.005, Vec3::X),
    (0.025, Vec3::Z),
    (0.012, Vec3::ONE),
    (0.018, Vec3::X),
    (0.003, Vec3::Z),
    (0.015, Vec3::Y),
    (0.008, Vec3::ONE),
];

struct Stack {
    grid: Grid,
    border: u16,
    depths: &'static [usize],
    per_layer: usize,
}

impl Stack {
    fn parse(label: &str) -> Self {
        let (name, _) = label.split_once(',').unwrap();
        let mut grid = Grid::parse(label, name).unwrap();
        let name = name
            .strip_suffix("-desc-cost")
            .or_else(|| name.strip_suffix("-cost"))
            .unwrap_or(name);
        let (border, depths): (u16, &[usize]) = match (name, grid.width) {
            ("sparse", 256 | 512) => (4, &[1, 2, 4, 8]),
            ("sparse", 1024) => (4, &[1, 2, 4]),
            ("wide", 512) => (44, &[1, 2, 4]),
            _ => panic!("use sparse[-cost],256|512|1024 or wide[-cost],512"),
        };
        // Area of sides, bottom, split top and central patch in logical pixels.
        // All edges are integral and all four lanes pass opaque depth.
        let w = usize::from(border);
        let area = 512 * w + (256 - 2 * w) * w + (192 - 2 * w) * w + 112 * 112;
        let per_layer = area * (grid.scale as usize).pow(2) * 4;
        grid.nodes = per_layer * depths.last().unwrap();
        Self {
            grid,
            border,
            depths,
            per_layer,
        }
    }

    fn panes(&self, depth: usize) -> Vec<Pane> {
        LAYERS[..depth]
            .iter()
            .flat_map(|&(z, colour)| {
                sweep::rectangles(self.border)
                    .map(|rect| Pane::new(rect, [z; 2], colour.extend(0.5)))
            })
            .collect()
    }
}

#[test]
fn stack_capacity_stays_within_the_verified_binding_limit() {
    for label in ["sparse,256", "sparse,512", "wide,512", "sparse,1024"] {
        let stack = Stack::parse(label);
        let grid = stack.grid;
        assert!(grid.nodes * size_of::<Node>() <= 128 * 1024 * 1024);
        assert_eq!(grid.nodes, stack.per_layer * stack.depths.last().unwrap());
        assert_eq!(
            stack.per_layer,
            if stack.border == 4 { 16320 } else { 47040 } * (grid.scale as usize).pow(2) * 4
        );
    }
}

fn verify_stack(trial: &Tiled, control: Option<&Evidence>, stack: &Stack) {
    let mut occupancy = None;
    for &depth in stack.depths {
        let mut panes = stack.panes(depth);
        let name = format!("layers-{depth}");
        let case = Case {
            name: &name,
            panes: &panes,
            background: Vec4::ZERO,
            opaque: 0.,
        };
        let (counts, hash, attempts) = trial.verify_frame(control, &case);
        assert_eq!(attempts, depth * stack.per_layer);
        assert_eq!(counts, *occupancy.get_or_insert(counts));
        eprintln!("layers,{depth},attempts={attempts}");
        if depth > 1 {
            // Distinct depths make the result independent of submission order.
            panes.reverse();
            let reverse = Case {
                name: &name,
                panes: &panes,
                background: Vec4::ZERO,
                opaque: 0.,
            };
            let reversed = trial.run(&reverse, control.is_some(), stack.grid.nodes);
            assert_eq!(reversed.attempts, attempts);
            assert_eq!(blake3::hash(bytemuck::cast_slice(&reversed.sparse)), hash);
            if attempts == stack.grid.nodes {
                // Lose exactly one node. No path may publish a partial frame.
                let failed = trial.run(&reverse, control.is_some(), attempts - 1);
                assert_eq!(failed.attempts, attempts);
                assert!(
                    failed
                        .raw
                        .iter()
                        .all(|v| v[3] == half::f16::NEG_ONE.to_bits())
                );
                assert!(
                    failed
                        .sparse
                        .iter()
                        .chain(&failed.dense)
                        .all(|&v| v == [0; 4])
                );
            }
        }
    }
}

fn time_stack(trial: &Tiled, stack: &Stack, descending: bool) {
    // Fix both addresses and capacity across all layer counts.
    let scan = trial.work(stack.grid.nodes, Dispatch::Parallel);
    let alias = |dispatch| Work {
        dispatch,
        ..scan.clone()
    };
    let marked = alias(Dispatch::Direct);
    let dense = alias(Dispatch::Dense);
    // Move the shallowest case out of the first timing block without
    // changing layer submission order or reallocating the node pool.
    let mut depths = stack.depths.to_vec();
    if descending {
        depths.reverse();
    }
    for depth in depths {
        let panes = stack.panes(depth);
        let case = Case {
            name: &format!("layers-{depth}"),
            panes: &panes,
            background: Vec4::ZERO,
            opaque: 0.,
        };
        for (series, pair) in [
            ("aa", [&marked, &marked]),
            ("marked", [&marked, &scan]),
            ("dense", [&dense, &scan]),
            (cost::STAGES, [&marked, &scan]),
        ] {
            let attempts = cost::measure(trial, &case, true, series, pair);
            assert_eq!(attempts, depth * stack.per_layer);
        }
    }
}

#[test]
#[ignore = "supervised 4x HDR overdraw trial, release only for timings"]
fn mesh_layers() {
    let label = supervised_case();
    let stack = Stack::parse(&label);
    let timed = label.contains("-cost,");
    if timed {
        assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
    }
    let (mut app, camera) = fixture_app(&label, stack.grid);
    let control = (!timed).then(|| correctness::compare_half_opacity(&mut app, camera));
    let trial = Tiled::new(&app, stack.grid, Dispatch::Parallel);
    if let Some(frame) = &control {
        verify_stack(&trial, Some(frame), &stack);
    } else {
        time_stack(&trial, &stack, label.contains("-desc-cost,"));
    }
    driver::summary(&mut app, &label).unwrap();
}

// Small, coincident panes force exact ties on both sides of the local
// threshold. Verify the same stacks with zero and two participating clouds.
fn verify_boundary(trial: &Tiled, control: &Evidence) {
    let centre = clouds(control, UVec2::splat(SIZE / 2), 0);
    assert_eq!(centre.len(), 2);
    let z = centre[0].depth;
    for depth in [2, 3, 4, 5, 6, 7, 8, 9, 33] {
        let panes: Vec<_> = (0..depth)
            .map(|i| Pane::full([z; 2], LAYERS[i % LAYERS.len()].1))
            .collect();
        for sources in [None, Some(control)] {
            let case = Case {
                name: &format!("boundary-{depth}-clouds-{}", sources.is_some()),
                panes: &panes,
                background: Vec4::ZERO,
                opaque: 0.,
            };
            let (_, _, attempts) = trial.verify_frame(sources, &case);
            assert_eq!(attempts, depth * LANES);
        }
    }
}

// Draw all 4! depth permutations in disjoint patches. The GPU may link
// fragments in any order. Each patch must match the sorted CPU reference.
fn verify_permutations(trial: &Tiled) {
    let mut panes = Vec::new();
    for patch in 0..24u16 {
        let x = f32::from(patch) * 8.;
        let rect = Rect::new(x, 0., x + 8., 8.);
        let mut order = [0, 1, 2, 3];
        let mut rank = usize::from(patch);
        for i in (1..4).rev() {
            order.swap(i, rank % (i + 1));
            rank /= i + 1;
        }
        for index in order {
            let (z, colour) = LAYERS[index];
            panes.push(Pane::new(rect, [z; 2], colour.extend(0.5)));
        }
    }
    let case = Case {
        name: "permutations",
        panes: &panes,
        background: Vec4::ZERO,
        opaque: 0.,
    };
    let (_, _, attempts) = trial.verify_frame(None, &case);
    assert_eq!(attempts, 24 * 8 * 8 * 4 * 4);
}

fn time_sort(trial: &Tiled, stack: &Stack, sort: SampleSort, descending: bool, with_clouds: bool) {
    let selection = trial.work(stack.grid.nodes, trial.candidate);
    let variant = |method| Work {
        direct: sort_pipeline(
            trial.view.world.resource::<RenderDevice>(),
            "resolve_direct",
            method,
        ),
        ..selection.clone()
    };
    // Use identical allocations and dispatch in every pair. Each comparison
    // times both arms directly rather than subtracting unrelated medians.
    let candidate = variant(sort);
    let mut pairs = vec![("aa", &selection, &selection)];
    let insertion;
    let four;
    if sort == SampleSort::InsertEight {
        pairs.push(("insert", &selection, &candidate));
    } else {
        insertion = variant(SampleSort::InsertEight);
        pairs.push(("network", &selection, &candidate));
        pairs.push(("from_insert", &insertion, &candidate));
        if sort == SampleSort::NetworkEight {
            four = variant(SampleSort::NetworkFour);
            pairs.push(("from_four", &four, &candidate));
        }
    }
    pairs.push((cost::STAGES, &selection, &candidate));
    measure_pairs(trial, stack, with_clouds, descending, &pairs);
}

fn measure_pairs(
    trial: &Tiled,
    stack: &Stack,
    with_clouds: bool,
    descending: bool,
    pairs: &[(&str, &Work, &Work)],
) {
    let mut depths = stack.depths.to_vec();
    if descending {
        depths.reverse();
    }
    for depth in depths {
        let case = Case {
            name: &format!("layers-{depth}"),
            panes: &stack.panes(depth),
            background: Vec4::ZERO,
            opaque: 0.,
        };
        for &(series, first, second) in pairs {
            let attempts = cost::measure(trial, &case, with_clouds, series, [first, second]);
            assert_eq!(attempts, depth * stack.per_layer);
        }
    }
}

#[test]
#[ignore = "supervised 4x HDR local sort trial, release only for timings"]
fn insertion_sort() {
    compare_sort(SampleSort::InsertEight);
}

#[test]
#[ignore = "supervised 4x HDR sorting network trial, release only for timings"]
fn network_sort() {
    compare_sort(SampleSort::NetworkFour);
}

#[test]
#[ignore = "supervised 4x HDR eight-key network trial, release only for timings"]
fn network_eight() {
    compare_sort(SampleSort::NetworkEight);
}

#[test]
#[ignore = "supervised 4x HDR tile-local mesh storage trial"]
fn scatter_eight() {
    compare_sort(SampleSort::ScatterEight);
}

fn time_storage(trial: &Tiled, stack: &Stack, with_clouds: bool, descending: bool) {
    let device = trial.view.world.resource::<RenderDevice>();
    // Share every allocation, including the one extra word per tile that
    // scatter uses for its final sample. The control ignores this tail.
    let mut scatter = trial.work(stack.grid.nodes, Dispatch::Scatter);
    scatter.direct = sort_pipeline(device, "resolve_direct", SampleSort::ScatterEight);
    let linked = Work {
        dispatch: trial.candidate,
        direct: sort_pipeline(device, "resolve_direct", SampleSort::NetworkEight),
        ..scatter.clone()
    };
    measure_pairs(
        trial,
        stack,
        with_clouds,
        descending,
        &[
            ("aa", &linked, &linked),
            ("scatter", &linked, &scatter),
            (cost::STAGES, &linked, &scatter),
        ],
    );
}

fn compare_sort(sort: SampleSort) {
    let label = supervised_case();
    let (dispatch, case) = Dispatch::comparison(&label);
    // Keep projection, mesh coverage and capacity fixed when removing the
    // two clouds. The mesh-only series isolates the cost at exactly N keys.
    let mesh_only = case.starts_with("mesh-");
    let mut stack = Stack::parse(case.strip_prefix("mesh-").unwrap_or(case));
    if stack.depths.last() == Some(&8) {
        stack.depths = match sort {
            SampleSort::NetworkFour => &[1, 2, 3, 4, 5, 8],
            SampleSort::NetworkEight | SampleSort::ScatterEight if mesh_only => &[5, 6, 7, 8],
            SampleSort::NetworkEight | SampleSort::ScatterEight => &[1, 2, 3, 4, 5, 6, 7, 8],
            _ => stack.depths,
        };
    }
    let timed = case.contains("-cost,");
    if timed {
        assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
    }
    let (mut app, camera) = fixture_app(&label, stack.grid);
    let control =
        (!timed && !mesh_only).then(|| correctness::compare_half_opacity(&mut app, camera));
    let mut trial = Tiled::new(&app, stack.grid, dispatch);
    if timed && sort == SampleSort::ScatterEight {
        time_storage(&trial, &stack, !mesh_only, case.contains("-desc-cost,"));
    } else if timed {
        time_sort(
            &trial,
            &stack,
            sort,
            case.contains("-desc-cost,"),
            !mesh_only,
        );
    } else {
        // Only direct varies. Listed and dense remain exact controls.
        if sort == SampleSort::ScatterEight {
            trial.candidate = Dispatch::Scatter;
        }
        let device = trial.view.world.resource::<RenderDevice>();
        trial.direct = sort_pipeline(device, "resolve_direct", sort);
        verify_stack(&trial, control.as_ref(), &stack);
        if stack.grid.width == SIZE
            && let Some(frame) = &control
        {
            verify_boundary(&trial, frame);
            if sort != SampleSort::InsertEight {
                verify_permutations(&trial);
            }
            if sort == SampleSort::ScatterEight {
                verify_union(&trial, frame);
            }
        }
        // Verify additional timed controls on the same inputs outside timing.
        if sort == SampleSort::NetworkEight && stack.depths.contains(&6) {
            if !mesh_only {
                stack.depths = &[6, 7];
            }
            for method in [SampleSort::InsertEight, SampleSort::NetworkFour] {
                trial.direct = sort_pipeline(device, "resolve_direct", method);
                verify_stack(&trial, control.as_ref(), &stack);
            }
        } else if sort == SampleSort::NetworkFour && stack.depths.contains(&5) {
            trial.direct = sort_pipeline(device, "resolve_direct", SampleSort::InsertEight);
            stack.depths = &[3, 5];
            verify_stack(&trial, control.as_ref(), &stack);
        }
    }
    driver::summary(&mut app, &label).unwrap();
}
