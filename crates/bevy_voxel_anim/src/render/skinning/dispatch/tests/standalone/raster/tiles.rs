//! Dense tile mask control for small, heavily overlapping scenes. One bit
//! per priority means a tile never drops a point or requires an overflow pass.

mod compact;
mod profile;

use super::*;
use wgpu::BufferDescriptor;

const TILES: &str = include_str!("tiles.wesl");
const SIDE: u32 = 8;
const RECORD: u64 = 24;

struct Kernels {
    bin: ComputePipeline,
    shade: ComputePipeline,
}

struct Tiled {
    masks: Buffer,
    records: Buffer,
    bins: Vec<BindGroup>,
    shade: BindGroup,
    grid: UVec2,
    samples: u32,
}

fn scratch(grid: UVec2, ranks: u32, limit: u64) -> Option<(u64, u64)> {
    let tiles = u64::from(grid.x) * u64::from(grid.y);
    let words = tiles.checked_mul(u64::from(ranks.div_ceil(32)))?;
    let records = u64::from(ranks) * RECORD;
    let masks = words.checked_mul(4)?;
    (words > 0 && u32::try_from(words).is_ok() && records.max(masks) <= limit)
        .then_some((masks, records))
}

#[test]
fn mask_budget_includes_the_last_partial_word() {
    let grid = UVec2::new(2, 3);
    assert_eq!(scratch(grid, 32, 1024), Some((24, 768)));
    assert_eq!(scratch(grid, 33, 1024), Some((48, 792)));
    assert_eq!(scratch(grid, 33, 791), None);
    assert_eq!(scratch(UVec2::splat(256), 2_009, 1_048_576), None);
}

#[test]
fn tile_layout_matches_the_budget() {
    let module = validate(TILES, None).unwrap();
    for (name, size) in [
        ("bin_points", [128, 1, 1]),
        ("shade_tiles", [SIDE, SIDE, 1]),
    ] {
        let entry = module.entry_points.iter().find(|e| e.name == name).unwrap();
        assert_eq!(entry.workgroup_size, size);
    }
    let mut strides = Vec::new();
    for (_, var) in module.global_variables.iter() {
        if let Some(binding) = &var.binding
            && matches!(binding.binding, 4 | 5)
            && let naga::TypeInner::Array { stride, .. } = module.types[var.ty].inner
        {
            strides.push(u64::from(stride));
        }
    }
    assert_eq!(strides, [RECORD; 2]);
}

impl Kernels {
    fn new(renderer: &Rasteriser) -> Self {
        assert!(matches!(renderer.coverage, Coverage::Billboards { .. }));
        Self {
            bin: kernel(&renderer.gpu, TILES, "bin_points", None),
            shade: kernel(&renderer.gpu, TILES, "shade_tiles", None),
        }
    }

    fn prepare(&self, renderer: &Rasteriser, frame: &Frame) -> Tiled {
        let device = &renderer.gpu.0;
        let grid = frame.size.map(|n| n.div_ceil(SIDE));
        // Frame preparation has already checked the total rank count.
        let ranks = frame.batches.iter().map(|b| b.count * b.layers).sum();
        let limits = device.limits();
        let limit = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let (mask_bytes, record_bytes) = scratch(grid, ranks, limit)
            .expect("dense tile trial requires nonempty input within the device budget");
        let allocate = |size| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let masks = allocate(mask_bytes);
        let records = allocate(record_bytes);
        let layout = BindGroupLayout::from(self.bin.get_bind_group_layout(0));
        let bins = frame
            .batches
            .iter()
            .map(|batch| {
                device.create_bind_group(
                    "Bin projected squares",
                    &layout,
                    &BindGroupEntries::sequential((
                        batch.params.as_entire_binding(),
                        frame.staged_centres().as_entire_binding(),
                        batch.points.as_entire_binding(),
                        masks.as_entire_binding(),
                        records.as_entire_binding(),
                    )),
                )
            })
            .collect();
        // Only viewport dimensions and sample count are shared across batches.
        let shade = device.create_bind_group(
            "Resolve tile samples",
            &BindGroupLayout::from(self.shade.get_bind_group_layout(0)),
            &BindGroupEntries::with_indices((
                (0, frame.batches[0].params.as_entire_binding()),
                (5, records.as_entire_binding()),
                (6, frame.winners.as_entire_binding()),
                (7, frame.colors.as_entire_binding()),
                (8, masks.as_entire_binding()),
            )),
        );
        Tiled {
            masks,
            records,
            bins,
            shade,
            grid,
            samples: renderer.coverage.samples(),
        }
    }

    fn bin(&self, encoder: &mut wgpu::CommandEncoder, frame: &Frame, tiled: &Tiled) {
        encoder.clear_buffer(&tiled.masks, 0, None);
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&self.bin);
        for (batch, group) in frame.batches.iter().zip(&tiled.bins) {
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(batch.count.div_ceil(128), batch.layers, 1);
        }
    }

    fn shade(&self, encoder: &mut wgpu::CommandEncoder, tiled: &Tiled) {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&self.shade);
        pass.set_bind_group(0, &*tiled.shade, &[]);
        pass.dispatch_workgroups(tiled.grid.x, tiled.grid.y, tiled.samples);
    }

    fn check(&self, renderer: &Rasteriser, frame: &Frame, tiled: &Tiled, expected: &[Pixel]) {
        let mut encoder = renderer.gpu.0.create_command_encoder(&default());
        // A stale direct result must never conceal a missing write.
        for buffer in [&frame.winners, &frame.colors] {
            let poison = vec![0xcd; usize::try_from(buffer.size()).unwrap()];
            renderer.gpu.1.write_buffer(buffer, 0, &poison);
        }
        self.bin(&mut encoder, frame, tiled);
        self.shade(&mut encoder, tiled);
        renderer.gpu.1.submit([encoder.finish()]);
        let actual = frame.read(&renderer.gpu);
        assert_eq!(actual.len(), expected.len());
        for (i, (got, want)) in actual.iter().zip(expected).enumerate() {
            assert_eq!(got, want, "tile mismatch at sample {i}");
        }
    }
}

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn tile_edges_and_rank_boundaries() {
    let first = vec![point(0); 33];
    let mut second = vec![point(0); 31];
    second[30].color = LinearRgba::BLACK;
    let mut back = Instance::new(0..33);
    back.world.w_axis = Vec4::new(-1.05, 0., 0.5, 1.);
    back.outline = Some((-Vec3::Z * 0.1, 0xff00_00ff));
    let mut front = Instance::new(0..31);
    front.page = 1;
    front.world.w_axis = Vec4::new(-0.1, 0., 0.5, 1.);
    for samples in [1, 4] {
        let renderer = Rasteriser::with_coverage(Coverage::Billboards {
            samples,
            right: Vec3::X,
            up: Vec3::Y,
        });
        let kernels = Kernels::new(&renderer);
        let frame = renderer.prepare(
            UVec2::new(35, 19),
            Mat4::IDENTITY,
            &[&first, &second],
            &[back.clone(), front.clone()],
        );
        let expected = renderer.verified(&frame);
        for owner in [0, 33, 66, 97] {
            assert!(expected.iter().any(|p| p.owner == owner), "missing {owner}");
        }
        let tiled = kernels.prepare(&renderer, &frame);
        kernels.check(&renderer, &frame, &tiled, &expected);
        compact::check_edges(&renderer, &frame, &tiled, &expected);
    }
}
