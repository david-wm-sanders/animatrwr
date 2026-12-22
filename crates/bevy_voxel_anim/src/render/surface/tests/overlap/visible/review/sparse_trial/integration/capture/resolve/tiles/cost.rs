//! Paired GPU intervals on frozen input. Measure the entire varying part:
//! clear heads, rasterise panes, build tiles if enabled, sort and blend.
//! Output inspection and hash checks live in the separate `tile_union` run.
use super::*;

const PAIRS: u32 = 48;
const WARMUP: u32 = 12;
// Each profiled arm uses four stamps for dense, five for direct and six for scatter.
// A whole-interval pair uses only the two endpoints per arm.
pub(super) const STAGES: &str = "stages";

pub(super) fn measure(
    trial: &Tiled,
    case: &Case,
    clouds: bool,
    series: &str,
    work: [&Work; 2],
) -> usize {
    let world = trial.view.world;
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let gpu = device.wgpu_device();
    assert!(gpu.features().contains(
        wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
    ));
    let profile = series == STAGES;
    let widths = work.map(|w| match (profile, w.dispatch) {
        (false, _) => 2,
        (true, Dispatch::Dense) => 4,
        (true, Dispatch::Scatter) => 6,
        (true, _) => 5,
    });
    let count = PAIRS * (widths[0] + widths[1]);
    let queries = gpu.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("mesh capture through overlay blend"),
        ty: wgpu::QueryType::Timestamp,
        count,
    });
    let bytes = u64::from(count) * 8;
    let timestamps = device.create_buffer(&BufferDescriptor {
        label: Some("mixed GPU intervals"),
        size: bytes,
        usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let inputs = trial.prepare(case, clouds);
    let mut encoder = device.create_command_encoder(&default());
    let mut next = 0;
    for pair in 0..WARMUP + PAIRS {
        // Alternate BA and AB. Finish on B so a shared allocation retains
        // the candidate mask for the untimed coverage check.
        for position in 0..2 {
            let arm = ((pair + position + 1) % 2) as usize;
            let mut stamp = |encoder: &mut CommandEncoder| {
                if pair >= WARMUP {
                    encoder.write_timestamp(&queries, next);
                    next += 1;
                }
            };
            stamp(&mut encoder);
            trial.record(&mut encoder, &inputs, work[arm], |encoder| {
                if profile {
                    stamp(encoder);
                }
            });
            stamp(&mut encoder);
        }
    }
    assert_eq!(next, count);
    encoder.resolve_query_set(&queries, 0..count, &timestamps, 0);
    queue.submit([encoder.finish()]);
    let stamps = read::<u64>(world, &timestamps, bytes);
    assert_eq!(stamps.len(), count as usize);
    report(
        case.name,
        series,
        &stamps,
        widths,
        f64::from(queue.get_timestamp_period()),
    );
    check_submission(trial, case, clouds, series, work)
}

fn check_submission(
    trial: &Tiled,
    case: &Case,
    clouds: bool,
    series: &str,
    work: [&Work; 2],
) -> usize {
    let world = trial.view.world;
    let capacity = trial.grid.capacity(case);
    // Check the final submission outside the timed region. Catch a missing
    // cloud gather or unexpected overflow before accepting a fast interval.
    // With shared storage only the final arm's directory survives.
    let first = usize::from(work[0].lists.0.id() == work[1].lists.0.id());
    let mut attempts = 0;
    for arm in &work[first..] {
        let heads = &arm.lists.0;
        let words = read::<u32>(world, heads, heads.size());
        attempts = words[0] as usize;
        assert!(attempts <= capacity);
        if arm.dispatch == Dispatch::Dense {
            continue;
        }
        // The linked control can share scatter's larger allocation. Only
        // scatter owns the extra tile ends after the common masks.
        let len = 1 + trial.grid.samples + arm.dispatch.directory_words(trial.grid) as usize;
        let masks = if arm.pixel.is_some() {
            let start = 1 + trial.grid.samples / 4;
            assert_eq!(words.len(), start + trial.grid.count);
            &words[start..]
        } else {
            directory(&words[..len], arm.dispatch, trial.grid)
        };
        let active = masks.iter().filter(|&&mask| mask != 0).count();
        assert_eq!(masks.iter().any(|mask| mask & !MESH != 0), clouds);
        assert_eq!(
            masks.iter().any(|mask| mask & MESH != 0),
            !case.panes.is_empty()
        );
        if case.name == "filled" {
            assert_eq!(active, trial.grid.count);
        }
        if trial.grid.width == SIZE
            && trial.candidate == Dispatch::Direct
            && !case.name.starts_with("layers-")
        {
            let expected = match case.name {
                "cloud" => 380,
                "mesh" => 16,
                "disjoint" => 396,
                "overlap" => 417,
                "filled" => trial.grid.count,
                _ => unreachable!(),
            };
            assert_eq!(active, expected);
        }
        eprintln!(
            "coverage,{},{series},{:?},{active},{}",
            case.name, arm.dispatch, trial.grid.count
        );
    }
    attempts
}

// Restore the requested arm order from alternating BA and AB submissions.
// Dense never builds a mask, so its mask interval is exactly zero.
fn report(name: &str, series: &str, mut stamps: &[u64], widths: [u32; 2], period: f64) {
    assert!(period > 0.);
    let ns = |ticks| f64::from(u32::try_from(ticks).unwrap()) * period;
    for pair in 0..PAIRS {
        let mut totals = [0.; 2];
        for position in 0..2 {
            let arm = ((pair + position + 1) % 2) as usize;
            let count = widths[arm] as usize;
            let (times, rest) = stamps.split_at(count);
            stamps = rest;
            assert!(
                times.windows(2).all(|t| t[1] > t[0]),
                "invalid GPU interval"
            );
            totals[arm] = ns(times[count - 1] - times[0]);
            if series == STAGES {
                if let [start, count, prefix, scatter, resolve, end] = times {
                    let [count, prefix, scatter, resolve, blend] = [
                        count - start,
                        prefix - count,
                        scatter - prefix,
                        resolve - scatter,
                        end - resolve,
                    ]
                    .map(ns);
                    eprintln!(
                        "scatter,{name},{pair},{arm},{count},{prefix},{scatter},{resolve},{blend}"
                    );
                    continue;
                }
                let [capture, masks, resolve, blend] = stage_ticks(times).map(ns);
                eprintln!("passes,{name},{pair},{arm},{capture},{masks},{resolve},{blend}");
            }
        }
        eprintln!("cost,{name},{series},{pair},{},{}", totals[0], totals[1]);
    }
}

fn stage_ticks(times: &[u64]) -> [u64; 4] {
    match *times {
        [start, capture, resolve, blend] => {
            [capture - start, 0, resolve - capture, blend - resolve]
        }
        [start, capture, masks, resolve, blend] => [
            capture - start,
            masks - capture,
            resolve - masks,
            blend - resolve,
        ],
        _ => unreachable!(),
    }
}

#[test]
fn profile_preserves_the_whole_interval() {
    assert_eq!(stage_ticks(&[10, 12, 19, 22]), [2, 0, 7, 3]);
    assert_eq!(stage_ticks(&[10, 12, 13, 19, 22]), [2, 1, 6, 3]);
}

pub(super) fn measure_shared(trial: &Tiled, case: &Case, clouds: bool, profile: bool) {
    let capacity = trial.grid.capacity(case);
    // Reuse identical GPU addresses across A/A and A/C. Even the
    // dense arm clears the mask tail, but never reads or marks it.
    let direct = trial.work(capacity, trial.candidate);
    let alias = |dispatch| Work {
        dispatch,
        ..direct.clone()
    };
    let dense = alias(Dispatch::Dense);
    measure(trial, case, clouds, "aa", [&dense, &dense]);
    measure(trial, case, clouds, "ac", [&dense, &direct]);
    if matches!(trial.candidate, Dispatch::Serial | Dispatch::Parallel) {
        // Direct paired comparisons avoid subtracting independent medians.
        let marked = alias(Dispatch::Direct);
        measure(trial, case, clouds, "marked", [&marked, &direct]);
        if trial.candidate == Dispatch::Parallel {
            let serial = alias(Dispatch::Serial);
            measure(trial, case, clouds, "serial", [&serial, &direct]);
        }
    }
    if profile {
        // Keep the uninterrupted comparison above as a perturbation control.
        measure(trial, case, clouds, STAGES, [&dense, &direct]);
    }
}

#[test]
#[ignore = "supervised release GPU timestamps only"]
fn tile_cost() {
    let label = supervised_case();
    let shared = label.starts_with("tile-shared,");
    let name = if shared { "tile-shared" } else { "tile-cost" };
    let grid =
        Grid::parse(&label, name).expect("use tile-cost or tile-shared with an approved width");
    assert_eq!(std::env::var("RWR_SURFACE_GPU").as_deref(), Ok("1"));
    let (mut app, _) = fixture_app(&label, grid);
    let trial = Tiled::new(&app, grid, Dispatch::Direct);
    let [corner, band, full] = panes();
    for (name, clouds, panes) in [
        ("cloud", true, &[][..]),
        ("mesh", false, &[corner][..]),
        ("disjoint", true, &[corner][..]),
        ("overlap", true, &[corner, band][..]),
        ("filled", true, &[full][..]),
    ] {
        let case = Case {
            name,
            panes,
            background: Vec4::ZERO,
            opaque: 0.,
        };
        if shared {
            measure_shared(&trial, &case, clouds, false);
            continue;
        }
        let capacity = grid.capacity(&case);
        // Pair direct with each control to avoid comparing across blocks.
        for (series, paths) in [
            ("aa", [Dispatch::Dense, Dispatch::Dense]),
            ("ab", [Dispatch::Dense, Dispatch::Listed]),
            ("ac", [Dispatch::Dense, Dispatch::Direct]),
            ("bc", [Dispatch::Listed, Dispatch::Direct]),
        ] {
            // The unsuffixed case keeps the original three-path comparison.
            if !label.contains(',') || !paths.contains(&Dispatch::Listed) {
                let work = paths.map(|path| trial.work(capacity, path));
                measure(&trial, &case, clouds, series, [&work[0], &work[1]]);
            }
        }
    }
    driver::summary(&mut app, &label).unwrap();
}
