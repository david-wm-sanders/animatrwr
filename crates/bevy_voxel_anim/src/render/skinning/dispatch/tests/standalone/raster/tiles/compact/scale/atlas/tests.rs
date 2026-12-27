use super::super::super::super::super::profile::supervised;
use super::*;
use gpu_benchmark::supervision;

const SIZE: UVec2 = UVec2::new(319, 317);
const EMPTY: [u32; 2] = [(-1f32).to_bits(), 0];
const LIMITS: Limits = Limits {
    binding: 128 * MIB,
    groups: 65_535,
    dimension: 8192,
};

fn pair() -> [Request; 2] {
    [
        Request {
            actor: 17,
            points: 2,
            pixels: URect::new(8, 8, 24, 24),
        },
        Request {
            actor: 42,
            points: 1,
            pixels: URect::new(16, 16, 32, 32),
        },
    ]
}

#[test]
fn actor_tiles_are_disjoint_and_bounded() {
    let mut requests = pair();
    let layout = Layout::new(SIZE, &requests, 16, &LIMITS).unwrap();
    assert_eq!(layout.winners, 8 * TILE_BYTES);
    assert_eq!(layout.regions[1].base, 4);
    assert_eq!(layout.regions[1].first, 4);
    assert_eq!(layout.regions[1].actor, 42);
    assert_eq!(layout.shade, UVec3::new(2, 2, 8));
    assert_eq!(layout.buffers[0], 6 * RECORD);
    assert_eq!(size_of::<Region>(), 32);
    let main = Layout::for_style(SIZE, &requests, 8, &LIMITS, Style::Main).unwrap();
    let mut batch = pair();
    batch[0].points = 100;
    let bare = Layout::for_style(SIZE, &batch, 8, &LIMITS, Style::Main).unwrap();
    let classic = Layout::new(SIZE, &batch, 16, &LIMITS).unwrap();
    assert_eq!(bare.bins.x, 1);
    assert_eq!(classic.bins.x, 2);
    assert_eq!(main.buffers[0], 3 * RECORD);
    assert_eq!(main.regions[1].first, 2);
    assert_eq!(main.winners, layout.winners);
    assert_eq!(main.shade, layout.shade);
    let reject = |requests: &[Request]| Layout::new(SIZE, requests, 16, &LIMITS).err();
    requests[1].points = PAGE_POINTS;
    assert_eq!(reject(&requests), Some(Stop::Budget));
    requests[1].points = u32::MAX;
    assert_eq!(reject(&requests), Some(Stop::Overflow));
    requests[1].points = 1;
    requests[1].actor = 17;
    assert_eq!(reject(&requests), Some(Stop::View));
    requests[1].actor = 42;
    requests[1].pixels.max.x = 320;
    assert_eq!(reject(&requests), Some(Stop::View));
    let small = Limits {
        groups: 7,
        ..LIMITS
    };
    assert_eq!(
        Layout::new(SIZE, &pair(), 16, &small).err(),
        Some(Stop::Dispatch)
    );
    let large = [Request {
        actor: 1,
        points: 1,
        pixels: URect::new(0, 0, 3840, 2160),
    }];
    assert_eq!(
        Layout::new(UVec2::new(3840, 2160), &large, 8, &LIMITS).err(),
        Some(Stop::Binding)
    );
}

#[test]
fn compact_dispatch_bounds_each_actor_before_summing() {
    let mut actors = pair();
    for actor in &mut actors {
        actor.pixels = URect::new(0, 0, 40, 24);
    }
    // Each 5 x 3 tile rectangle needs 3 x 2 potentially active blocks.
    let layout = |groups| {
        Layout::for_style(
            SIZE,
            &actors,
            16,
            &Limits { groups, ..LIMITS },
            Style::StandardCompact,
        )
    };
    assert_eq!(layout(11).err(), Some(Stop::Dispatch));
    assert!(layout(12).is_ok());
}

#[test]
fn bounded_counting_requires_device_support_and_explicit_selection() {
    let waves = wgpu::Features::SUBGROUP;
    assert_eq!(count_rounds(None, waves), 0);
    assert_eq!(count_rounds(Some("direct"), waves), 0);
    for (mode, cap) in [("first", 1), ("2", 2), ("3", 3), ("4", 4)] {
        assert_eq!(count_rounds(Some(mode), wgpu::Features::empty()), 0);
        assert_eq!(count_rounds(Some(mode), waves), cap);
        for style in [Style::Classic, Style::Main] {
            let flags = count_flags(cap, style);
            let module = validate(ATLAS, Some(&flags)).unwrap();
            assert_eq!(kernel_bindings(&module, "bin_grouped_tiles"), [3, 4, 7, 16]);
        }
        let flags = format!("{},CHECK_GROUPS", count_flags(cap, Style::Main));
        let probe = validate(ATLAS, Some(&flags)).unwrap();
        assert_eq!(kernel_bindings(&probe, "check_grouped_writes"), [4]);
    }
}

#[test]
fn two_round_scatter_uses_the_direct_list_bindings() {
    assert_eq!(count_rounds(Some("2+scatter"), wgpu::Features::empty()), 0);
    assert_eq!(count_rounds(Some("2+scatter"), wgpu::Features::SUBGROUP), 2);
    for style in [Style::Classic, Style::Main] {
        let flags = format!("{},GROUPED_SCATTER", count_flags(2, style));
        let module = validate(ATLAS, Some(&flags)).unwrap();
        assert_eq!(
            kernel_bindings(&module, "bin_grouped_tiles"),
            [3, 4, 5, 7, 8, 16]
        );
    }
}

#[test]
#[should_panic(expected = "unknown RWR_WAVE_COUNT")]
fn reject_unqualified_grouping_cap() {
    count_rounds(Some("5"), wgpu::Features::SUBGROUP);
}

#[test]
fn tiled_shader_bindings() {
    for flags in ["WAVE_AUDIT", "MAIN_ONLY,WAVE_AUDIT"] {
        let traced = validate(ATLAS, Some(flags)).unwrap();
        for entry in ["count_actor_tiles", "fill_actor_tiles"] {
            assert_eq!(kernel_bindings(&traced, entry), [3, 4, 5, 7, 8, 16, 18]);
        }
    }
    let module = validate(ATLAS, None).unwrap();
    for entry in ["count_actor_tiles", "fill_actor_tiles"] {
        assert_eq!(kernel_bindings(&module, entry), [3, 4, 5, 7, 8, 16]);
    }
    for entry in ["shade_actor_tiles", "shade_actor_pixels"] {
        assert_eq!(kernel_bindings(&module, entry), [0, 3, 5, 8, 9, 11, 16, 17]);
    }
}

#[test]
fn candidate_shaders_share_bindings_and_budget() {
    for (feature, entry, expected) in [
        (None, "shade_candidates", 2048),
        (Some("PACKED"), "shade_candidates", 2048),
        (Some("PACKED,DEPTH_REJECT"), "shade_candidates", 2064),
        (Some("PACKED,FOUR_PX"), "shade_quadrant", 512),
        (Some("PACKED,LOCAL_TILE"), "shade_local", 2048),
        (Some("PACKED,LOCAL_TILE,REUSE"), "shade_local", 512),
        (Some("PACKED,FOUR_PX,SHORT_GROUP"), "shade_quadrant", 512),
    ] {
        let module = validate(DISTRIBUTE, feature).unwrap();
        assert_eq!(kernel_bindings(&module, entry), [0, 3, 5, 8, 9, 11, 16, 17]);
        let mut layout = naga::proc::Layouter::default();
        layout.update(module.to_ctx()).unwrap();
        let bytes: u32 = module
            .global_variables
            .iter()
            .filter(|(_, v)| v.space == naga::AddressSpace::WorkGroup)
            .map(|(_, v)| layout[v.ty].size)
            .sum();
        assert_eq!(bytes, expected);
    }
}

fn alternatives(k: &Kernels) -> impl Iterator<Item = Traversal> + use<> {
    let packed = k.packed.is_some();
    eprintln!("Packed workgroup winners supported: {packed}");
    [Traversal::Pixel, Traversal::Split]
        .into_iter()
        .chain(packed.then_some(Traversal::Packed))
}

fn square(x: u32, y: u32, side: u32, z: f32) -> [u32; 6] {
    [
        x * 256,
        y * 256,
        (x + side) * 256,
        (y + side) * 256,
        z.to_bits(),
        0xff00_ffff,
    ]
}

fn run(gpu: &RenderResources, k: &Kernels, page: &Page, status: u32) -> Vec<[u32; 2]> {
    let mut encoder = gpu.0.create_command_encoder(&default());
    page.encode(&mut encoder, k);
    gpu.1.submit([encoder.finish()]);
    assert_eq!(words(gpu, &page.status), [status]);
    let result = words(gpu, &page.winners).as_chunks::<2>().0.to_vec();
    if status != 0 {
        assert!(result.iter().all(|&key| key == EMPTY));
    }
    result
}

fn inspect_pair(renderer: &Rasteriser, k: &Kernels, depth: &Buffer) {
    let gpu = &renderer.gpu;
    let main = square(16, 16, 2, 0.6);
    let mut ranks = [
        main,
        main,
        square(15, 15, 4, 0.5),
        [0; 6],
        square(16, 16, 2, 0.4),
        square(16, 16, 4, 0.3),
    ];
    let records = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(&ranks),
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
    });
    let prepare = |capacity| {
        let layout = Layout::new(SIZE, &pair(), capacity, &LIMITS).unwrap();
        Page::prepare(renderer, k, layout, &records, depth).unwrap()
    };
    // Two main references, four straddling outline references, then
    // one reference for each layer of the second actor.
    let page = prepare(8);
    let hits = run(gpu, k, &page, 0);
    assert_eq!(page.directory.size(), 64);
    assert_eq!(hits.len(), 8 * 256);
    // Tile 3 and tile 4 both start at pixel (16,16). A depth tie
    // survives. Two identical main candidates select the later point.
    let at =
        |tile: usize, pixel: usize| &hits[(tile * 64 + pixel) * 4..(tile * 64 + pixel + 1) * 4];
    assert_eq!(
        at(3, 0),
        &[
            [0.6f32.to_bits(), 3],
            EMPTY,
            [0.6f32.to_bits(), 3],
            [0.6f32.to_bits(), 3]
        ]
    );
    assert_eq!(
        at(4, 0),
        &[[0.4f32.to_bits(), 1], EMPTY, EMPTY, [0.4f32.to_bits(), 1]]
    );
    assert_eq!(at(3, 2), &[[0.5f32.to_bits(), 2]; 4]);
    assert_eq!(at(4, 2), &[[0.3f32.to_bits(), 2]; 4]);
    assert_eq!(at(4, 4), &[EMPTY; 4]);
    assert_eq!(run(gpu, k, &page, 0), hits);
    run(gpu, k, &prepare(7), 2);
    // An unanticipated footprint must reject everything, then leave
    // no stale samples or status when a subsequent frame is empty.
    ranks[0] = square(7, 7, 1, 0.7);
    gpu.1
        .write_buffer(&records, 0, bytemuck::cast_slice(&ranks));
    run(gpu, k, &page, 3);
    ranks.fill([0; 6]);
    gpu.1
        .write_buffer(&records, 0, bytemuck::cast_slice(&ranks));
    assert!(run(gpu, k, &page, 0).iter().all(|&key| key == EMPTY));
}

// Tile totals alone would also pass if every lane silently wrote directly.
// Check each elected leader, retired follower and remaining direct writer.
fn inspect_grouped_writes(renderer: &Rasteriser, cap: u32) {
    let gpu = &renderer.gpu;
    let flags = format!("{},CHECK_GROUPS", count_flags(cap, Style::Main));
    let pipeline = kernel(gpu, ATLAS, "check_grouped_writes", Some(&flags));
    let output = renderer.storage(bytemuck::cast_slice(&[[u32::MAX; 3]; 128]));
    let group = bind(gpu, &pipeline, &[(4, &output)]);
    let mut encoder = gpu.0.create_command_encoder(&default());
    dispatch(&mut encoder, &pipeline, &group, UVec3::ONE);
    gpu.1.submit([encoder.finish()]);
    for &[index, size, amount] in words(gpu, &output).as_chunks::<3>().0 {
        assert!(index < size && size <= 128);
        let expected = if index == 0 {
            0
        } else if index <= cap {
            1 + (size - 1 - index) / 5
        } else {
            u32::from((index - 1) % 5 >= cap)
        };
        assert_eq!(amount, expected, "cap {cap}, writer {index} of {size}");
    }
}

// Count before scan resets the cursors. A sparse wave starts with a hole,
// then visits tiles A, B, A. The second workgroup has only five valid ranks.
fn inspect_sparse_counts(renderer: &Rasteriser, k: &Kernels, depth: &Buffer) {
    let gpu = &renderer.gpu;
    let mut ranks = [[0; 6]; 133];
    ranks[1] = square(8, 8, 1, 0.5);
    ranks[2] = square(16, 8, 1, 0.5);
    ranks[3] = ranks[1];
    // Separate horizontal and vertical crossings leave offset (1,1)
    // empty even though the wave covers two columns and two rows.
    ranks[4] = square(16, 16, 1, 0.5);
    ranks[5] = square(15, 8, 2, 0.5);
    ranks[6] = square(8, 15, 2, 0.5);
    ranks[129] = square(16, 16, 1, 0.5);
    ranks[132] = ranks[129];
    let records = renderer.storage(bytemuck::cast_slice(&ranks));
    let request = Request {
        points: 133,
        ..pair()[0]
    };
    let layout = Layout::for_style(SIZE, &[request], 10, &LIMITS, Style::Main).unwrap();
    let page = Page::prepare(renderer, k, layout, &records, depth).unwrap();
    let mut encoder = gpu.0.create_command_encoder(&default());
    page.reset_bins(&mut encoder);
    page.count(&mut encoder, k);
    gpu.1.submit([encoder.finish()]);
    assert_eq!(words(gpu, &page.status), [0]);
    assert_eq!(words(gpu, &page.cursors), [4, 2, 1, 3]);

    // Check every slot at exact capacity, including the direct remainder
    // and the partial second workgroup. A missing write leaves the sentinel.
    let untouched = [u32::MAX; 10];
    gpu.1
        .write_buffer(&page.ids, 0, bytemuck::cast_slice(&untouched));
    run(gpu, k, &page, 0);
    let mut ids = words(gpu, &page.ids);
    for range in [0..4, 4..6, 6..7, 7..10] {
        ids[range].sort_unstable();
    }
    assert_eq!(ids, [1, 3, 5, 6, 2, 5, 6, 4, 129, 132]);

    // Keep the other three real counters. Force their sum to overflow
    // without allocating billions of references. Scatter must stay idle.
    gpu.1
        .write_buffer(&page.cursors, 0, bytemuck::bytes_of(&u32::MAX));
    gpu.1
        .write_buffer(&page.ids, 0, bytemuck::cast_slice(&untouched));
    let mut encoder = gpu.0.create_command_encoder(&default());
    page.scan_and_shade(&mut encoder, k, &mut |_| {}, |_| {});
    gpu.1.submit([encoder.finish()]);
    assert_eq!(words(gpu, &page.status), [1]);
    assert_eq!(words(gpu, &page.ids), untouched);
}

// These controls use absolute offsets, exact ID capacities and synthetic
// depth. The paired range trials exercise relative offsets with the same
// packed shading code and actor directory.
fn fixture_layout(mut layout: Layout, raster: RasterTiles) -> Layout {
    if raster != RasterTiles::Eight {
        let ids = u32::try_from(layout.buffers[5] / 4).unwrap();
        layout.subdivide(raster, ids, LIMITS.groups, LIMITS.binding);
    }
    layout
}

fn inspect_main(renderer: &Rasteriser, k: &Kernels, depth: &Buffer, raster: RasterTiles) {
    let same = square(16, 16, 2, 0.6);
    let ranks = [same, same, square(16, 16, 2, 0.4)];
    let records = renderer.storage(bytemuck::cast_slice(&ranks));
    let prepare = |capacity| {
        let layout = Layout::for_style(SIZE, &pair(), capacity, &LIMITS, Style::Main).unwrap();
        Page::prepare(renderer, k, fixture_layout(layout, raster), &records, depth).unwrap()
    };
    let hits = run(&renderer.gpu, k, &prepare(3), 0);
    let mut expected = vec![EMPTY; 8 * 256];
    for (tile, key) in [(3, [0.6f32.to_bits(), 3]), (4, [0.4f32.to_bits(), 1])] {
        for px in [0, 1, 8, 9] {
            expected[tile * 256 + px * 4..tile * 256 + px * 4 + 4].fill(key);
        }
        expected[tile * 256 + 1] = EMPTY;
    }
    expected[4 * 256 + 2] = EMPTY;
    assert_eq!(hits, expected);
    run(&renderer.gpu, k, &prepare(2), 2);
}

fn inspect_edge(
    renderer: &Rasteriser,
    k: &Kernels,
    depth: &Buffer,
    style: Style,
    raster: RasterTiles,
) {
    let request = Request {
        actor: 91,
        points: 1,
        pixels: URect::new(318, 316, 319, 317),
    };
    let layout = fixture_layout(
        Layout::for_style(SIZE, &[request], 1, &LIMITS, style).unwrap(),
        raster,
    );
    let mut partial = square(318, 316, 1, 0.75);
    partial[2] -= 128;
    let records = renderer.storage(bytemuck::cast_slice(
        &[partial, [0; 6]][..style.layers() as usize],
    ));
    let page = Page::prepare(renderer, k, layout, &records, depth).unwrap();
    let hits = run(&renderer.gpu, k, &page, 0);
    let mut expected = vec![EMPTY; 256];
    for lane in [0, 2] {
        expected[(4 * 8 + 6) * 4 + lane] = [0.75f32.to_bits(), 1];
    }
    assert_eq!(hits, expected);
}

// A partial near square leaves holes along its right edge. Repeated
// equal-depth ranks must survive the bound, and a farther full square
// must fill every remaining sample, including across the quadrant seam.
fn inspect_rejection(renderer: &Rasteriser, k: &Kernels, depth: &Buffer) {
    let mut front = square(0, 0, 8, 0.8);
    front[2] -= 128;
    let mut points = vec![front; 80];
    points.push(square(0, 0, 8, 0.2));
    let records = renderer.storage(bytemuck::cast_slice(&points));
    let request = Request {
        actor: 0,
        points: 81,
        pixels: URect::new(0, 0, 8, 8),
    };
    let layout = Layout::for_style(SIZE, &[request], 81, &LIMITS, Style::Main).unwrap();
    let page = Page::prepare(renderer, k, layout, &records, depth).unwrap();
    let hits = run(&renderer.gpu, k, &page, 0);
    for (slot, &key) in hits.iter().enumerate() {
        let hole = slot / 4 % 8 == 7 && slot % 2 == 1;
        let expected = if hole {
            [0.2f32.to_bits(), 161]
        } else {
            [0.8f32.to_bits(), 159]
        };
        assert_eq!(key, expected);
    }
}

#[test]
#[ignore = "supervised GPU storage checks, no animation assets required"]
fn verify_actor_tiles() {
    use live::ordering::cooperation::{self, Trial};
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let renderer = Rasteriser::build(grid::axes(), false);
    let gpu = &renderer.gpu;
    let mut app = supervised(gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let mut k = Kernels::new(gpu);
    let mut opaque = vec![[0u32; 4]; SIZE.element_product() as usize];
    opaque[(16 * SIZE.x + 16) as usize] = [0., 1., 0.6, 0.4].map(f32::to_bits);
    let depth = renderer.storage(bytemuck::cast_slice(&opaque));
    supervision::admit_timing(&mut app, "actor-tiles").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    for traversal in std::iter::once(Traversal::Sample).chain(alternatives(&k)) {
        k.traversal = traversal;
        inspect_pair(&renderer, &k, &depth);
        app.update();
        inspect_edge(&renderer, &k, &depth, Style::Classic, RasterTiles::Eight);
        app.update();
    }
    for style in [
        Style::Standard,
        Style::Enhanced,
        Style::StandardReject,
        Style::EnhancedReject,
        Style::StandardCompact,
        Style::EnhancedCompact,
    ] {
        live::contours::check_depth(&renderer, style);
        app.update();
    }
    let mut main = Kernels::for_style(gpu, Style::Main);
    if main.count_rounds != 0 {
        inspect_grouped_writes(&renderer, main.count_rounds);
    }
    inspect_sparse_counts(&renderer, &main, &depth);
    for traversal in std::iter::once(Traversal::Sample).chain(alternatives(&main)) {
        main.traversal = traversal;
        inspect_main(&renderer, &main, &depth, RasterTiles::Eight);
        inspect_edge(&renderer, &main, &depth, Style::Main, RasterTiles::Eight);
        app.update();
    }
    if main.packed.is_some() && main.count_rounds == 0 && !main.trace_waves {
        main.traversal = Traversal::Packed;
        for shape in [
            RasterTiles::Four,
            RasterTiles::FourShort,
            RasterTiles::Reject,
            RasterTiles::Local,
            RasterTiles::Reuse,
        ] {
            let bins = shape.bins();
            let flags = bins.flags("MAIN_ONLY");
            main.count = kernel(gpu, ATLAS, "count_actor_tiles", Some(&flags));
            main.scatter = kernel(gpu, ATLAS, "fill_actor_tiles", Some(&flags));
            main.packed = Some(kernel(
                gpu,
                DISTRIBUTE,
                shape.entry(),
                Some(&shape.flags("PACKED")),
            ));
            if shape == RasterTiles::Reject {
                inspect_rejection(&renderer, &main, &depth);
            }
            inspect_main(&renderer, &main, &depth, bins);
            inspect_edge(&renderer, &main, &depth, Style::Main, bins);
            eprintln!("verified_quadrant,{shape:?}");
            app.update();
        }
        if cooperation::supported(gpu.0.features()) {
            for trial in [
                Trial::Wave,
                Trial::Later,
                Trial::Vote,
                Trial::Lockstep,
                Trial::Combine,
            ] {
                main.packed = Some(kernel(
                    gpu,
                    DISTRIBUTE,
                    "shade_candidates",
                    Some(&trial.flags("PACKED")),
                ));
                inspect_main(&renderer, &main, &depth, RasterTiles::Eight);
                inspect_edge(&renderer, &main, &depth, Style::Main, RasterTiles::Eight);
                inspect_rejection(&renderer, &main, &depth);
                eprintln!("verified_wave,{trial:?}");
                app.update();
            }
        }
    }
    supervision::boundary(&mut app, "after").unwrap();
}

// Same tile shader and rank ordering as 8C. Each control uses one actor
// and two records per point. Only the isolated fixtures seed opaque depth.
#[test]
#[ignore = "8D.1 supervised sparse, close-up, depth stack and opaque controls"]
fn verify_sample_work() {
    assert!(std::env::var_os("RWR_GPU_GUARD").is_some());
    let renderer = Rasteriser::build(grid::axes(), false);
    let gpu = &renderer.gpu;
    let mut app = supervised(gpu);
    supervision::admit(&mut app, "startup").unwrap();
    app.update();
    let mut k = Kernels::new(gpu);
    supervision::admit_timing(&mut app, "sample-work").unwrap();
    supervision::boundary(&mut app, "before").unwrap();
    let size = UVec2::splat(128);
    for (step, (name, n, width)) in [
        ("sparse", 256u32, 1),
        ("close", 1, 112),
        ("stack", 256, 6),
        ("opaque", 256, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let mut records = Vec::new();
        for layer in 0..2 {
            for i in 0..n {
                let (x, y, depth) = match name {
                    "stack" => (61, 61, 0.5 + f32::from(u16::try_from(i).unwrap()) / 1024.),
                    "close" => (8, 8, 0.5),
                    _ => (i % 16 * 8 + 3, i / 16 * 8 + 3, 0.5),
                };
                records.push(square(
                    x - layer,
                    y - layer,
                    width + 2 * layer,
                    depth - f32::from(u16::try_from(layer).unwrap()) * 0.125,
                ));
            }
        }
        let mut opaque = vec![[0; 4]; size.element_product() as usize];
        if name == "opaque" {
            for row in opaque.chunks_exact_mut(size.x as usize) {
                row[..64].fill([1f32.to_bits(); 4]);
            }
        }
        let input = renderer.storage(bytemuck::cast_slice(&records));
        let depth = renderer.storage(bytemuck::cast_slice(&opaque));
        let request = Request {
            actor: 0,
            points: n,
            pixels: URect {
                min: UVec2::ZERO,
                max: size,
            },
        };
        let layout = Layout::new(size, &[request], 2048, &LIMITS).unwrap();
        let page = Page::prepare(&renderer, &k, layout, &input, &depth).unwrap();
        k.traversal = Traversal::Sample;
        let hits = run(gpu, &k, &page, 0);
        for traversal in alternatives(&k) {
            k.traversal = traversal;
            assert_eq!(run(gpu, &k, &page, 0), hits, "{name} {traversal:?}");
        }
        let refs = words(gpu, &page.headers)
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| v[1])
            .sum::<u32>();
        let mut work = live::work::Work::default();
        work.read_page(
            gpu,
            &page,
            bytemuck::cast_slice(&records),
            refs,
            Some(&opaque),
        );
        eprintln!("control,{step},{name},{n},{refs}");
        let won = work.report(step, u64::from(refs));
        assert_eq!(won, hits.iter().filter(|v| v[1] != 0).count() as u64);
        let expected = match name {
            "stack" => [0, 0, 255, 0, 0, 1],
            "opaque" => [0, 128, 0, 0, 0, 128],
            _ => [0, 0, 0, 0, 0, u64::from(n)],
        };
        assert_eq!(work.points, expected);
        app.update();
    }
    supervision::boundary(&mut app, "after").unwrap();
}
