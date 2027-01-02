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
            include_str!("../../../../../bevy_animated_pointclouds/src/voxel_commands.wesl"),
            "embedded://bevy_animated_pointclouds/voxel_commands.wesl",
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
    let check = |commands: &mut Commands, mask: &Buffer, revision, masks: &[u32]| {
        let mut encoder = ComputeEncoder::default();
        commands
            .dispatch((mask, revision), &cache, &gpu.0, &gpu.1, &mut encoder)
            .unwrap();
        encoder.submit(&gpu.1);
        commands
            .dispatch((mask, revision), &cache, &gpu.0, &gpu.1, &mut encoder)
            .unwrap();
        let mut pending = PendingCommandBuffers::default();
        encoder.enqueue(&mut pending);
        assert!(pending.is_empty());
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
    };
    check(&mut commands, &mask, 1, &masks);
    // Stable masks do not imply stable depth-tie order, model sizes or runs.
    commands.members.values_mut().swap(0, 1);
    check(&mut commands, &mask, 1, &masks);
    commands.members.values_mut()[0].y += 6;
    check(&mut commands, &mask, 1, &masks);
    commands.runs.values_mut()[0].z = 18;
    check(&mut commands, &mask, 1, &masks);
    commands.arguments.reserve(1024, &gpu.0);
    check(&mut commands, &mask, 1, &masks);
    commands.counts.reserve(32, &gpu.0);
    check(&mut commands, &mask, 1, &masks);

    // Clear in place, then replace the mask without advancing its revision.
    masks.fill(0);
    gpu.1.write_buffer(&mask, 0, bytemuck::cast_slice(&masks));
    check(&mut commands, &mask, 2, &masks);
    masks.fill(u32::MAX);
    let replacement = gpu.0.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("replacement camera masks"),
        usage: BufferUsages::STORAGE,
        contents: bytemuck::cast_slice(&masks),
    });
    check(&mut commands, &replacement, 2, &masks);
}
