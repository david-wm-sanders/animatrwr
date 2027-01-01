//! Exercise the viewer's shared contour pass on a single synthetic block.
use super::with_gpu;
use crate::{
    point_pool::tests::read_buffer,
    render::test_support::{
        raster::bind,
        shader::{CONTOURS, ULTRA_CONTOURS, kernel},
    },
};
use bevy::{
    prelude::default,
    render::render_resource::{BufferInitDescriptor, BufferUsages},
};

// The view stores four samples per pixel, in row-major 8 x 8 tiles.
fn key(x: usize, y: usize) -> usize {
    ((y / 8 * 2 + x / 8) * 64 + y % 8 * 8 + x % 8) * 4
}

// Red exteriors make any tint leaking into the neutral creases visible.
const INK: u32 = 0xff00_00ff;
const FRONT: u32 = 0.8f32.to_bits();
const REAR: u32 = 0.01f32.to_bits();
const SELECTED_FRONT: u32 = FRONT | (1 << 30);
const SELECTED_REAR: u32 = REAR | (2 << 30);

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn standard_coverage_preserves_unclaimed_colour_and_depth() {
    with_gpu(|gpu| {
        let pipeline = kernel(&gpu, CONTOURS, "contours", Some(ULTRA_CONTOURS));
        let storage = |contents: &[u8]| {
            gpu.0.create_buffer_with_data(&BufferInitDescriptor {
                label: None,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC | BufferUsages::COPY_DST,
                contents,
            })
        };
        let size = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
            label: None,
            usage: BufferUsages::UNIFORM,
            contents: bytemuck::bytes_of(&[0u32, 0, 16, 16, 0, 0, 0, 0]),
        });
        let mut hits = [[0u32; 2]; 1024];
        // One foreground point, a rear body two pixels to its right, then two
        // identical white creases below them with different contrast settings.
        for (x, y, depth, actor) in [
            (6, 5, FRONT, 0),
            (8, 5, REAR, 1),
            (2, 13, FRONT, 2),
            (3, 13, REAR, 2),
            (11, 13, FRONT, 3),
            (12, 13, REAR, 3),
        ] {
            hits[key(x, y)..][..4].fill([depth, 2 * actor + 1]);
        }
        let mut walls = [0u32; 1024];
        walls[(3 * 16 + 6) * 4..][..4].fill(0.9f32.to_bits());
        let sources = storage(bytemuck::cast_slice(&[
            0u32,
            u32::MAX,
            1,
            u32::MAX,
            2,
            u32::MAX,
            3,
            u32::MAX,
        ]));
        let mut brushes = [[1f32.to_bits(), 0.1f32.to_bits(), INK, 1f32.to_bits(), 0]; 4];
        // The front contour must take ownership of only the lanes it
        // covers. The other lanes keep the rear selection and exact depth.
        brushes[0][4] = 1 << 30;
        brushes[1][4] = 2 << 30;
        brushes[2][3] = 0.4f32.to_bits();
        let paint = storage(bytemuck::cast_slice(&brushes));
        let saved = storage(&[0; 8192]);
        let group = bind(
            &gpu,
            &pipeline,
            &[
                (0, &size),
                (1, &sources),
                (3, &paint),
                (4, &storage(bytemuck::cast_slice(&hits))),
                (5, &saved),
                (6, &storage(bytemuck::cast_slice(&[[0u32, 1]; 5]))),
                (
                    16,
                    &storage(bytemuck::cast_slice(&[0u32, 0, 2, 2, 0, 0, 4, 0])),
                ),
                (17, &storage(bytemuck::cast_slice(&walls))),
            ],
        );
        for (width, count) in [(1f32, 0), (1.25, 1), (1.5, 2), (1.75, 3), (2., 4)] {
            gpu.1.write_buffer(&paint, 0, bytemuck::bytes_of(&width));
            let mut encoder = gpu.0.create_command_encoder(&default());
            {
                let mut pass = encoder.begin_compute_pass(&default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &*group, &[]);
                pass.dispatch_workgroups(1, 1, 4);
            }
            gpu.1.submit([encoder.finish()]);
            let bytes = read_buffer(&gpu, &saved);
            let out: &[[u32; 2]] = bytemuck::cast_slice(&bytes);
            let mut covered = 0;
            for lane in 0..4 {
                let sample = |x, y| out[key(x, y) + lane];
                assert_eq!(sample(5, 5), [SELECTED_FRONT, INK]);
                assert_eq!(sample(6, 5), [SELECTED_FRONT, u32::MAX]);
                assert_eq!(sample(6, 3), [0, 0]);
                if sample(4, 5) == [SELECTED_FRONT, INK] {
                    covered += 1;
                    assert_eq!(sample(8, 5), [SELECTED_FRONT, INK]);
                } else {
                    assert_eq!(sample(4, 5), [0, 0]);
                    assert_eq!(sample(8, 5), [SELECTED_REAR, u32::MAX]);
                }
                assert_eq!(sample(3, 13), [REAR, 0xffcc_cccc]);
                assert_eq!(sample(12, 13)[0], REAR);
                assert!(matches!(sample(12, 13)[1], 0xff7f_7f7f | 0xff80_8080));
            }
            assert_eq!(covered, count, "width {width}");
        }
    });
}
