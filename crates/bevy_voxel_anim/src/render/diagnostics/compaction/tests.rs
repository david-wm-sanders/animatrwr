//! Exercise the real kernel with two views and adversarial masks. Guard
//! words between remap ranges catch scatter past the last surviving point.
use super::*;
use crate::point_pool::tests::{new_device, read_buffer};

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn compact_points_and_commands_across_batches_and_views() {
    let gpu = new_device();
    let device = &gpu.0;
    let pipeline = layer_pipeline(device, 2);
    let mut capacity = 1;
    let mut words = 3;
    let mut jobs = Vec::new();
    for count in [31u32, 32, 33, 4095, 4096, 4097, 16384, 4097] {
        jobs.push(Job {
            slot: 511 - 37 * u32::try_from(jobs.len()).unwrap(),
            count,
            centre_start: capacity,
            coverage_start: 0,
            mask_start: words,
        });
        capacity += count + 1;
        words += count.div_ceil(32);
    }
    // Neither command order nor slot order matches remap address order.
    jobs.rotate_left(3);
    let capacity = capacity as usize;
    let words = words as usize;
    let views = [0, 1].map(|_| {
        let buffers = Compaction::new(device, &jobs, capacity);
        let mask = device.create_buffer(&BufferDescriptor {
            label: None,
            size: words as u64 * 4,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        (buffers, mask)
    });
    let mut expected = [0, 1].map(|_| vec![0u32; capacity]);
    // Reuse commands and remaps. An empty draw must replace the previous
    // count without writing to the now-unused prefix. Leave padding bits set.
    for pattern in [u32::MAX, 0, 0xaaaa_aaaa, 0x8000_0001, 0x0000_0100] {
        let mut enc = device.create_command_encoder(&default());
        let mut references = Vec::new();
        for ((buffers, input), (remap, value)) in views
            .iter()
            .zip(expected.iter_mut().zip([pattern, !pattern]))
        {
            let mut masks = vec![u32::MAX; words];
            let mut commands = Vec::new();
            for job in &jobs {
                let mut written = 0;
                for point in 0..job.count {
                    let word = job.mask_start + point / 32;
                    let bit = 1 << (point % 32);
                    if value & bit == 0 {
                        masks[word as usize] &= !bit;
                    } else {
                        remap[(job.centre_start + written) as usize] = point;
                        written += 1;
                    }
                }
                commands.extend([written * 6, 2, 0, 0, job.slot * 2]);
            }
            references.push(commands);
            gpu.1.write_buffer(input, 0, bytemuck::cast_slice(&masks));
            buffers.dispatch(device, &mut enc, &pipeline, input);
        }
        gpu.1.submit([enc.finish()]);
        for ((buffers, _), (remap, commands)) in views.iter().zip(expected.iter().zip(references)) {
            assert_eq!(
                read_buffer(&gpu, &buffers.commands),
                bytemuck::cast_slice::<_, u8>(&commands)
            );
            let actual = read_buffer(&gpu, &buffers.remap);
            for (i, (&got, &want)) in bytemuck::cast_slice::<_, u32>(&actual)
                .iter()
                .zip(remap)
                .enumerate()
            {
                assert_eq!(got, want, "remap word {i}, pattern {pattern:x}");
            }
        }
    }
}
