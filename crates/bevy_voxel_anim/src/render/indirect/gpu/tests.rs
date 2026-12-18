use super::*;
use crate::point_pool::tests::{new_device, read_buffer};
use crate::render::indirect::Member;
use bevy::render::render_resource::BufferInitDescriptor;

#[test]
#[ignore = "requires a compute-capable graphics adapter"]
fn counted_commands_match_cpu_order_across_tiles_groups_and_empty_views() {
    let gpu = new_device();
    let mut cache = PipelineCache::new(gpu.0.clone(), true);
    let shader = Handle::default();
    cache.set_shader(
        shader.id(),
        Shader::from_wesl(
            include_str!("../../../voxel_commands.wesl"),
            "embedded://bevy_voxel_anim/voxel_commands.wesl",
        ),
    );
    let mut commands = Commands::new(&cache, Some(shader));
    cache.process_queue();

    // Camera one has two page runs. Camera two is empty and camera three
    // uses a non-monotonic selection with sparse slots across word boundaries.
    let mut masks = vec![0u32; 4 * 9];
    masks[9..18].fill(u32::MAX);
    masks[27..36].fill(0xa55a_8181);
    let mask = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("test camera masks"),
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        contents: bytemuck::cast_slice(&masks),
    });
    for (start, count, base) in [(0, 65, 9), (65, 201, 9), (266, 266, 18), (532, 266, 27)] {
        commands.runs.push(UVec4::new(start, count, base, 0));
        for i in 0..count {
            let slot = ((i + start) * 137) % 266;
            commands.members.push(UVec2::new(slot, (slot + 1) * 6));
        }
    }
    for _ in 0..2 {
        let mut encoder = ComputeEncoder::default();
        commands
            .dispatch(&mask, &cache, &gpu.0, &gpu.1, &mut encoder)
            .unwrap();
        encoder.submit(&gpu.1);
        let counts = read_buffer(&gpu, commands.counts.buffer().unwrap());
        let args = read_buffer(&gpu, commands.arguments.buffer().unwrap());
        for (i, run) in commands.runs.values().iter().enumerate() {
            let expected: Vec<_> = commands.members.values()
                [run.x as usize..(run.x + run.y) as usize]
                .iter()
                .filter(|member| {
                    masks[(run.z + member.x / 32) as usize] & (1 << (member.x % 32)) != 0
                })
                .map(|member| {
                    Member {
                        main: Entity::PLACEHOLDER.into(),
                        slot: member.x,
                        index_count: member.y,
                    }
                    .argument()
                    .unwrap()
                })
                .collect();
            assert_eq!(
                bytemuck::cast_slice::<u8, u32>(&counts)[i] as usize,
                expected.len()
            );
            let start = run.x as usize * ARGUMENT_BYTES;
            assert_eq!(
                &args[start..start + expected.len() * ARGUMENT_BYTES],
                bytemuck::cast_slice(expected.as_slice())
            );
        }
        masks.fill(0);
        gpu.1.write_buffer(&mask, 0, bytemuck::cast_slice(&masks));
    }
}
