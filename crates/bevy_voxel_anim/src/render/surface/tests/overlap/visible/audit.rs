//! D.5 correctness and work counters. These readbacks are deliberately
//! outside the live renderer and unsuitable for frame-time measurements.
use super::{Lane, Layout, Route, SIZE};
use bevy::{
    prelude::*,
    render::{render_resource::*, renderer::RenderDevice},
};

fn staging(device: &RenderDevice, size: u64) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("surface comparison"),
        size,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) struct Audit {
    winners: [Buffer; 2],
    reference: Buffer,
    scans: [Buffer; 2],
    commands: Buffer,
}

impl Audit {
    pub fn new(device: &RenderDevice, layout: &Layout) -> Self {
        Self {
            winners: [(); 2].map(|()| staging(device, layout.bytes)),
            scans: [(); 2].map(|()| {
                staging(
                    device,
                    u64::from(SIZE).pow(2) * 4 * size_of::<Lane>() as u64,
                )
            }),
            reference: staging(
                device,
                u64::from(SIZE).pow(2) * 4 * size_of::<Lane>() as u64,
            ),
            commands: staging(
                device,
                (layout.regions.len() * size_of::<DrawIndexedIndirectArgs>()) as u64,
            ),
        }
    }

    pub fn commands(&self, encoder: &mut CommandEncoder, offset: u64, commands: &Buffer) {
        encoder.copy_buffer_to_buffer(commands, 0, &self.commands, offset, commands.size());
    }

    pub fn winners(&self, encoder: &mut CommandEncoder, compact: bool, winners: &Buffer) {
        encoder.copy_buffer_to_buffer(
            winners,
            0,
            &self.winners[usize::from(compact)],
            0,
            winners.size(),
        );
    }

    pub fn reference(&self, encoder: &mut CommandEncoder, output: &Buffer) {
        encoder.copy_buffer_to_buffer(output, 0, &self.reference, 0, self.reference.size());
    }

    pub fn before_tile(&self, encoder: &mut CommandEncoder, index: usize, output: &Buffer) {
        let buffer = &self.scans[index];
        encoder.copy_buffer_to_buffer(output, 0, buffer, 0, buffer.size());
    }

    pub fn verify(
        &self,
        device: &RenderDevice,
        layout: &Layout,
        route: &Route,
        lanes: &[[Lane; 4]],
        mut inspect: impl FnMut(Entity, &[[u32; 4]], u32),
    ) {
        for buffer in [
            &self.winners[0],
            &self.winners[1],
            &self.reference,
            &self.scans[0],
            &self.scans[1],
            &self.commands,
        ] {
            buffer.slice(..).map_async(MapMode::Read, |r| r.unwrap());
        }
        device.poll(gpu_benchmark::readback_wait()).unwrap();
        let full = self.winners[0].slice(..).get_mapped_range().unwrap();
        let compact = self.winners[1].slice(..).get_mapped_range().unwrap();
        let samples: &[[u32; 4]] = bytemuck::cast_slice(&full);
        let filtered: &[[u32; 4]] = bytemuck::cast_slice(&compact);
        compare_winners(samples, filtered);
        let reference = self.reference.slice(..).get_mapped_range().unwrap();
        // The final readback is the 16 px scan. Compare the 3A full scan
        // and 8 px scan, including counters and linear overlay bits.
        for buffer in &self.scans {
            let bytes = buffer.slice(..).get_mapped_range().unwrap();
            super::identical(&bytes, bytemuck::cast_slice(lanes));
        }
        report(
            bytemuck::cast_slice(&reference),
            bytemuck::cast_slice(lanes),
        );
        let commands = self.commands.slice(..).get_mapped_range().unwrap();
        let draws: &[[u32; 5]] = bytemuck::cast_slice(&commands);
        assert_eq!(draws.len(), route.members.len());
        let mut retained = 0;
        let mut total = 0;
        for (&i, command) in layout.pages.iter().flatten().zip(draws) {
            let member = &route.members[i];
            assert_eq!(&command[1..], &[2, 0, 0, 2 * member.slot]);
            assert!(command[0] <= member.index_count && command[0].is_multiple_of(6));
            // Indirect arguments follow page order. Winner ranges stay in
            // original draw order, even when the pages are visited backwards.
            let start = layout.words[i][6] as usize;
            let count = layout.regions[i].screen.size().element_product() as usize * 4;
            inspect(
                route.draws[i].0,
                &filtered[start..start + count],
                command[0] / 6,
            );
            retained += command[0] / 6;
            total += member.index_count / 6;
        }
        eprintln!("points {retained}/{total}");
        assert!(retained > 0, "the trial scenes must contain visible points");
        for tile in [8, 16, 32] {
            let counts = tiles(layout, samples, tile);
            eprintln!(
                "{tile}px tiles {}/{} occupied, {} clipped pixels",
                counts.occupied, counts.candidates, counts.clipped
            );
        }
    }
}

pub(super) fn skipped(lane: &Lane) -> u32 {
    bytemuck::cast_ref::<Lane, [u32; 8]>(lane)[3]
}

pub(super) fn compare_winners(samples: &[[u32; 4]], filtered: &[[u32; 4]]) {
    assert_eq!(samples.len(), filtered.len());
    for (i, (a, b)) in samples.iter().zip(filtered).enumerate() {
        // Empty samples define depth only. Occupied samples include
        // depth bits, colour, alpha and the original point/layer ID.
        assert_eq!(a[0], b[0], "depth at sample {i}");
        if a[0] != (-1f32).to_bits() {
            assert_eq!(a, b, "winner at sample {i}");
        }
    }
}

// Matches compact/decode.wgsl. The last four words are the linear overlay bits.
fn report(reference: &[[u32; 8]], fast: &[[u32; 8]]) {
    assert_eq!(reference.len(), fast.len());
    let (mut covered, mut single, mut blends, mut skipped, mut cutoff) = (0, 0, 0, 0, 0);
    for (i, (a, b)) in reference.iter().zip(fast).enumerate() {
        assert_eq!(a[..2], b[..2], "coverage at {i}");
        assert_eq!(a[4..], b[4..], "linear overlay at {i}");
        assert_eq!([a[1], 0], [a[2], a[3]]);
        assert_eq!(b[2] + b[3], b[1]);
        covered += u32::from(b[1] > 0);
        single += u32::from(b[1] == 1);
        blends += a[2];
        skipped += b[3];
        cutoff += u32::from(b[3] > 0);
    }
    eprintln!("{single}/{covered} single, {skipped}/{blends} blends skipped at {cutoff} samples");
}

#[derive(Default)]
pub(super) struct Occupancy {
    pub candidates: u64,
    pub occupied: u64,
    pub clipped: u64,
    // Number of screen tiles with exactly N occupied character layers.
    pub layers: Vec<u64>,
}

// Count (instance, screen tile) pairs. Only depth is defined for empty
// samples. Even a fully transparent winner still owns its surface.
pub(super) fn tiles(layout: &Layout, samples: &[[u32; 4]], tile: u32) -> Occupancy {
    let cols = layout.size.x.div_ceil(tile);
    let rows = layout.size.y.div_ceil(tile);
    let mut layers = vec![0_usize; (cols * rows) as usize];
    let mut counts = Occupancy::default();
    let mut area = 0_u64;
    for (region, words) in layout.regions.iter().zip(&layout.words) {
        let screen = region.screen;
        let lo = screen.min / tile;
        let hi = (screen.max - UVec2::ONE) / tile;
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let start = UVec2::new(x, y) * tile;
                let rect = screen.intersect(URect::from_corners(start, start + UVec2::splat(tile)));
                let pixels = u64::from(rect.width()) * u64::from(rect.height());
                counts.candidates += 1;
                area += pixels;
                let hit = (rect.min.y..rect.max.y).any(|row| {
                    let first = words[6]
                        + 4 * ((row - screen.min.y) * screen.width() + rect.min.x - screen.min.x);
                    samples[first as usize..(first + 4 * rect.width()) as usize]
                        .iter()
                        .any(|s| s[0] != (-1f32).to_bits())
                });
                if hit {
                    counts.occupied += 1;
                    counts.clipped += pixels;
                    layers[(y * cols + x) as usize] += 1;
                }
            }
        }
    }
    assert_eq!(area * 4, samples.len() as u64);
    for n in layers {
        if counts.layers.len() <= n {
            counts.layers.resize(n + 1, 0);
        }
        counts.layers[n] += 1;
    }
    counts
}
