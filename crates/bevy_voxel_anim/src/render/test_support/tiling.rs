//! Dense masks, flat lists and two-level regions share one billboard projection.
//! Each bit indexes a point and layer in draw order. The masks provide an
//! independent membership check for compact bins on small scenes.
pub mod compact;

use super::{
    raster::{Coverage, Frame, Pixel, Rasteriser, bind},
    shader::kernel,
};
use crate::point_pool::tests::read_buffer;
use bevy::{
    prelude::*,
    render::{
        render_resource::{
            BindGroup, BindGroupEntries, BindGroupLayout, Buffer, BufferUsages, ComputePipeline,
        },
        settings::RenderResources,
    },
};
use wgpu::BufferDescriptor;

pub fn tile_grid(viewport: UVec2, side: u32) -> UVec2 {
    viewport.map(|n| n.div_ceil(side))
}

pub const TILES: &str = include_str!("tiles.wesl");
pub const SIDE: u32 = 8;
pub const RECORD: u64 = 24;

pub struct Kernels {
    bin: ComputePipeline,
    shade: ComputePipeline,
}

pub struct Tiled {
    pub masks: Buffer,
    pub records: Buffer,
    bins: Vec<BindGroup>,
    shade: BindGroup,
    grid: UVec2,
    samples: u32,
}

pub fn scratch(grid: UVec2, ranks: u32, limit: u64) -> Option<(u64, u64)> {
    let tiles = u64::from(grid.x) * u64::from(grid.y);
    let words = tiles.checked_mul(u64::from(ranks.div_ceil(32)))?;
    let records = u64::from(ranks) * RECORD;
    let masks = words.checked_mul(4)?;
    (words > 0 && u32::try_from(words).is_ok() && records.max(masks) <= limit)
        .then_some((masks, records))
}

impl Kernels {
    pub fn new(renderer: &Rasteriser) -> Self {
        assert!(matches!(renderer.coverage, Coverage::Billboards { .. }));
        Self {
            bin: kernel(&renderer.gpu, TILES, "bin_points", None),
            shade: kernel(&renderer.gpu, TILES, "shade_tiles", None),
        }
    }

    pub fn prepare(&self, renderer: &Rasteriser, frame: &Frame) -> Tiled {
        let device = &renderer.gpu.0;
        let grid = tile_grid(frame.size, SIDE);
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

    pub fn bin(&self, encoder: &mut wgpu::CommandEncoder, frame: &Frame, tiled: &Tiled) {
        encoder.clear_buffer(&tiled.masks, 0, None);
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&self.bin);
        for (batch, group) in frame.batches.iter().zip(&tiled.bins) {
            pass.set_bind_group(0, &**group, &[]);
            pass.dispatch_workgroups(batch.count.div_ceil(128), batch.layers, 1);
        }
    }

    pub fn shade(&self, encoder: &mut wgpu::CommandEncoder, tiled: &Tiled) {
        let mut pass = encoder.begin_compute_pass(&default());
        pass.set_pipeline(&self.shade);
        pass.set_bind_group(0, &*tiled.shade, &[]);
        pass.dispatch_workgroups(tiled.grid.x, tiled.grid.y, tiled.samples);
    }

    pub fn check(&self, renderer: &Rasteriser, frame: &Frame, tiled: &Tiled, expected: &[Pixel]) {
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
