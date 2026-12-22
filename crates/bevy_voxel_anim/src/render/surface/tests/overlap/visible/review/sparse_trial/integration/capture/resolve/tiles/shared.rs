//! Serial mixed views share one packed output with the dense control.
//! Verify the camera resolve before reusing its buffers. No timing here.
use super::*;
mod capacity;
use capacity::budget;

const MIB: u64 = 1024 * 1024;
const HD: UVec2 = UVec2::new(1920, 1080);

#[derive(Debug, Clone, Copy)]
enum Coverage {
    Full,
    Quarter,
    Strips,
}

impl Coverage {
    fn nodes(self, grid: Grid) -> usize {
        match self {
            Self::Full => grid.samples,
            _ => grid.samples / 4,
        }
    }

    // The green layer is nearest. The two clouds are red and blue.
    fn panes(self, width: u32) -> Vec<Pane> {
        // Pane coordinates use the original fixture's logical width.
        let edge = |x: u32| {
            let xy = UVec2::new(x * SIZE, width).as_vec2();
            xy.x / xy.y
        };
        let pane = |start, end| {
            Pane::new(
                Rect::new(edge(start), 0., edge(end), edge(width)),
                [1.; 2],
                Vec3::Y.extend(0.5),
            )
        };
        match self {
            Self::Full => vec![pane(0, width)],
            Self::Quarter => vec![pane(0, width / 4)],
            Self::Strips => (0..width).step_by(32).map(|x| pane(x, x + SIDE)).collect(),
        }
    }

    fn covered(self, x: usize, width: usize) -> bool {
        match self {
            Self::Full => true,
            Self::Quarter => x < width / 4,
            Self::Strips => x % 32 < 8,
        }
    }
}

// Two cloud jobs, the region uniform, a counter copy and the widest
// pane upload (one strip per 32 pixels). Readback staging is separate.
fn transient_bytes(width: u32) -> u64 {
    2 * size_of::<gather::Job>() as u64 + 32 + 4 + u64::from(width / 32) * size_of::<Pane>() as u64
}

#[test]
fn mixed_limits() {
    for size in [UVec2::splat(SIZE), HD, uhd::SIZE_4K] {
        let grid = Grid::new(size.x, size.y);
        assert_eq!(grid.count * 256, grid.samples);
        let mut limits = capacity::limits();
        let bytes = budget(grid, grid.samples, &limits).unwrap();
        limits.max_storage_buffer_binding_size = grid.samples as u64 * 32 - 1;
        assert!(budget(grid, grid.samples, &limits).is_none());
        assert_eq!(bytes + grid.bytes > 3072 * MIB, size == uhd::SIZE_4K);
        assert_eq!(
            budget(grid, 2 * grid.samples, &capacity::limits()).is_none(),
            size == uhd::SIZE_4K
        );
    }
}

fn verify(
    trial: &Tiled,
    work: &Work,
    inputs: &Inputs,
    coverage: Coverage,
    copy: &Buffer,
) -> blake3::Hash {
    let world = trial.view.world;
    let mut encoder = world
        .resource::<RenderDevice>()
        .create_command_encoder(&default());
    trial.record(&mut encoder, inputs, work, |_| {});
    let target = &trial.blend.scene.as_ref().unwrap().target;
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: copy,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(trial.grid.width * 8),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    world.resource::<RenderQueue>().submit([encoder.finish()]);
    // Mapping the ordered copy is the completion fence for this consumer.
    let pixels = read::<[u16; 4]>(world, copy, copy.size());
    let attempts = read::<u32>(world, &work.lists.0, 4)[0] as usize;
    assert_eq!(attempts, coverage.nodes(trial.grid));
    let rejected = attempts as u64 * size_of::<Node>() as u64 > work.lists.1.size();
    let width = trial.grid.width as usize;
    // A green-only comparison could miss a common failure of both cloud paths.
    // Check at least one interior pixel receives the full two-cloud stack.
    let mut overlap = false;
    for (i, pixel) in pixels.iter().enumerate() {
        if rejected {
            assert_eq!(*pixel, [0; 4], "partial frame at {i}");
        } else {
            let green = if coverage.covered(i % width, width) {
                half::f16::from_f32(0.5).to_bits()
            } else {
                0
            };
            assert_eq!(pixel[1], green, "mesh coverage at {i}");
            let alpha = if green == 0 { 0.75 } else { 0.875 };
            overlap |=
                pixel[0] != 0 && pixel[2] != 0 && pixel[3] == half::f16::from_f32(alpha).to_bits();
        }
    }
    assert!(rejected || overlap, "missing cloud pair");
    let hash = blake3::hash(bytemuck::cast_slice(&pixels));
    eprintln!(
        "serial,{coverage:?},{:?},attempts={attempts},rejected={rejected},{hash}",
        work.dispatch
    );
    hash
}

fn pair(trial: &Tiled, work: &Work, copy: &Buffer, coverage: Coverage) -> blake3::Hash {
    let panes = coverage.panes(trial.grid.width);
    let inputs = trial.prepare(
        &Case {
            name: "serial",
            panes: &panes,
            background: Vec4::ZERO,
            opaque: 0.,
        },
        true,
    );
    let pool = trial.view.scratch.pool.as_ref().unwrap();
    let used = count(trial.view.world, pool);
    assert_eq!(used as usize, 2 * trial.grid.count);
    let control = Work {
        dispatch: Dispatch::Dense,
        ..work.clone()
    };
    let expected = verify(trial, &control, &inputs, coverage, copy);
    let hash = verify(trial, work, &inputs, coverage, copy);
    assert_eq!(hash, expected);
    hash
}

#[test]
#[ignore = "requires supervised HDR 4x camera"]
fn shared_output() {
    let label = supervised_case();
    let (dispatch, case) = Dispatch::comparison(&label);
    let size = match case {
        "mixed,small" => UVec2::splat(SIZE),
        "mixed,1080" => HD,
        "mixed,4k" => uhd::SIZE_4K,
        _ => panic!("unknown case"),
    };
    let grid = Grid::new(size.x, size.y);
    let (mut app, camera, _) = correctness::coloured_arms();
    supervision::admit(&mut app, &label).unwrap();
    let limits = app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderDevice>()
        .limits();
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let total = budget(grid, grid.samples, &limits).expect("single layer must fit before resize");
    eprintln!("serial_budget,{size},binding={binding},total={total}");
    if size == uhd::SIZE_4K {
        uhd::preflight(&app, false);
    }
    app.world_mut()
        .get_mut::<Transform>(camera)
        .unwrap()
        .translation
        .z = 1.8;
    resize_view(&mut app, camera, size);
    let mut trial = Tiled::with_targets(&app, grid, dispatch, Targets::Camera);
    trial.direct = sort_pipeline(
        trial.view.world.resource(),
        "resolve_direct",
        SampleSort::NetworkEight,
    );
    let copy = trial.view.mesh.storage(grid.bytes / 4);
    let output = trial.view.mesh.storage(grid.bytes);
    for capacity in [grid.samples / 4, grid.samples] {
        let bound = budget(grid, capacity, &limits).unwrap();
        let lists = trial
            .view
            .mesh
            .allocate_lists(capacity, dispatch.directory_words(grid));
        let work = Work {
            packed: None,
            pixel: None,
            lists,
            dispatch,
            output: output.clone(),
            direct: trial.direct.clone(),
        };
        let scratch = &trial.view.scratch;
        let buffers = scratch.winners.size()
            + scratch.pool.as_ref().unwrap().slots.size()
            + scratch.rects.size()
            + trial.bins.size()
            + work.lists.0.size()
            + work.lists.1.size()
            + output.size();
        let camera_and_atlas = 120 * u64::from(size.x) * u64::from(size.y);
        let transient = transient_bytes(size.x);
        assert!(buffers + camera_and_atlas + transient <= bound);
        eprintln!("serial_storage,capacity={capacity},buffers={buffers},bound={bound}");
        if capacity == grid.samples {
            pair(&trial, &work, &copy, Coverage::Full);
        } else {
            let hash = pair(&trial, &work, &copy, Coverage::Quarter);
            pair(&trial, &work, &copy, Coverage::Strips);
            if size.x == SIZE {
                pair(&trial, &work, &copy, Coverage::Full);
                assert_eq!(hash, pair(&trial, &work, &copy, Coverage::Quarter));
            }
        }
    }
    driver::summary(&mut app, &label).unwrap();
}
