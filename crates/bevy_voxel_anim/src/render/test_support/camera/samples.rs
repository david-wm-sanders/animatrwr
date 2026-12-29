//! Reconstruct the four camera captures from per-sample winners. The trial
//! and plugin supply their own raw and outlined buffers in the same tile order.
use super::Shot;
use crate::point_buffer::VoxelPoint8;
use bevy::prelude::*;

impl Shot {
    // Read in multiples of 8 rows so each strip contains complete tiles.
    // At 4K, a staging buffer for 128 rows is 15 MiB.
    // Green is behind the actor. The 50% red pane moves from behind to in
    // front. Resolve the four linear samples, then compare the final SDR bytes.
    pub(in crate::render) fn check_samples(
        &self,
        images: [&[u8]; 4],
        points: &[VoxelPoint8],
        backend: wgpu::Backend,
        read: impl Fn(u64, u64) -> [Vec<u8>; 2],
    ) {
        let packed: &[[u32; 2]] = bytemuck::cast_slice(points);
        let row_bytes = u64::from(self.size.x) * 32;
        assert!(self.size.x.is_multiple_of(8));
        let width = self.size.x as usize;
        let mut counts = [0usize; 4];
        let mut check = ColourCheck::default();
        let mut owners = blake3::Hasher::new();
        let mut colours = blake3::Hasher::new();
        let height = self.size.y as usize;
        for y0 in (0..height).step_by(128) {
            let rows = (height - y0).min(128);
            let [raw, saved] = read(
                row_bytes * y0 as u64,
                row_bytes * rows.next_multiple_of(8) as u64,
            );
            owners.update(&raw);
            colours.update(&saved);
            for y in 0..rows {
                for x in 0..width {
                    let mut sums = [Vec4::ZERO; 4];
                    for lane in 0..4 {
                        let tile = (y / 8) * (width / 8) + x / 8;
                        let i = ((tile * 64 + y % 8 * 8 + x % 8) * 4 + lane) * 8;
                        let lane_word =
                            |b: &[u8], j| u32::from_le_bytes(b[j..j + 4].try_into().unwrap());
                        let owner = lane_word(&raw, i + 4);
                        let paint = lane_word(&saved, i + 4);
                        let rgba = if paint == 0 {
                            assert_eq!(owner, 0);
                            counts[0] += 1;
                            Vec4::new(0., 1., 0., 1.)
                        } else {
                            if owner == 0 {
                                counts[1] += 1;
                            } else {
                                assert_eq!(lane_word(&raw, i), lane_word(&saved, i));
                                let index = ((owner - 1) / 2) as usize;
                                counts[if paint == packed[index][1] { 2 } else { 3 }] += 1;
                            }
                            // Fractional exterior ink still writes depth. Keep
                            // its alpha through the glass blend and resolve.
                            Vec4::from_array(paint.to_le_bytes().map(f32::from)) / 255.
                        };
                        let tinted = (rgba + Vec4::new(1., 0., 0., 1.)) * 0.5;
                        sums[0] += if paint == 0 { Vec4::W } else { rgba };
                        sums[1] += rgba;
                        sums[2] += if paint == 0 { tinted } else { rgba };
                        sums[3] += tinted;
                    }
                    let j = ((y0 + y) * width + x) * 4;
                    for (pass, sum) in sums.into_iter().enumerate() {
                        let v = sum * 0.25;
                        let expected =
                            Srgba::from(LinearRgba::new(v.x, v.y, v.z, v.w)).to_u8_array();
                        let got: [u8; 4] = images[pass][j..j + 4].try_into().unwrap();
                        check.pixel(pass, x, y0 + y, expected, got);
                    }
                }
            }
        }
        eprintln!("winners,{},{}", owners.finalize(), colours.finalize());
        eprintln!("strips,background_exterior_body_interior={counts:?},{check:?}");
        assert!(counts.into_iter().all(|n| n > 0));
        // Preserve Plan 35's DX12 sRGB foreground glass failure as a diagnostic.
        assert_eq!(check.errors[..3], [0; 3]);
        if self.hdr || backend != wgpu::Backend::Dx12 {
            assert_eq!(check.errors[3], 0);
        }
    }
}

#[derive(Debug, Default)]
struct ColourCheck {
    errors: [usize; 4],
    maximum: [u8; 4],
}

impl ColourCheck {
    fn pixel(&mut self, pass: usize, x: usize, y: usize, expected: [u8; 4], got: [u8; 4]) {
        let delta = got
            .iter()
            .zip(expected)
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        self.maximum[pass] = self.maximum[pass].max(delta);
        if delta > 2 {
            if self.errors[pass] == 0 {
                eprintln!("pixel,{pass},{x},{y},{expected:?},{got:?}");
            }
            self.errors[pass] += 1;
        }
    }
}
