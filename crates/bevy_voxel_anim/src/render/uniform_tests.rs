use super::{Character, SkinnedUniforms, pack_pose_and_flags};
use bevy::{
    prelude::*,
    render::{
        render_resource::{DynamicUniformBuffer, ShaderType, encase},
        renderer::initialize_renderer,
        settings::{RenderResources, WgpuSettings},
    },
};

// Previous group 2 layout, for comparison with the combined record.
#[derive(Default, ShaderType)]
struct TransformAndIndices {
    world_from_local: Mat4,
    pose_slot: u32,
    point_offset: u32,
}

// The 6A.2 layout includes both independent widths and two full flag words.
#[derive(Default, ShaderType)]
struct UnpackedCharacter {
    world_from_local: Mat4,
    outline_color: Vec4,
    pose_slot: u32,
    point_offset: u32,
    point_size: f32,
    outline_offset: f32,
    outline_depth_offset: f32,
    outline_mode: u32,
    bone_color_mode: u32,
}

fn sample() -> Character {
    Character {
        world_from_local: Mat4::IDENTITY,
        packed_outline_color: super::pack_color([0.25, 0.5, 0.75, 1.0]),
        packed_pose_and_flags: 7 | super::FLAG_OUTLINE,
        point_offset: 91,
        billboard_width: 2.,
        outline_depth_offset: 2.5,
    }
}

#[test]
fn character_layout_matches_shader_offsets() {
    assert_eq!(TransformAndIndices::min_size().get(), 80);
    assert_eq!(UnpackedCharacter::min_size().get(), 112);
    assert_eq!(Character::min_size().get(), 96);
    let mut buffer = encase::UniformBuffer::new(Vec::<u8>::new());
    let data = sample();
    buffer.write(&data).unwrap();
    let bytes = buffer.into_inner();
    assert_eq!(bytes.len(), 96);
    assert_eq!(&bytes[..64], bytemuck::bytes_of(&data.world_from_local));
    assert_eq!(&bytes[64..68], &[64, 128, 191, 255]);
    assert_eq!(&bytes[68..72], &0x0001_0007u32.to_le_bytes());
    assert_eq!(&bytes[72..76], &91u32.to_le_bytes());
    assert_eq!(&bytes[76..80], &2f32.to_le_bytes());
    assert_eq!(&bytes[80..84], &2.5f32.to_le_bytes());
}

#[test]
fn flags_leave_all_sixteen_pose_bits_independent() {
    for (outline_mode, bone_color_mode, flags) in
        [(0, 0, 0), (1, 0, 0x10000), (0, 1, 0x20000), (1, 1, 0x30000)]
    {
        let appearance = SkinnedUniforms {
            outline_mode,
            bone_color_mode,
            ..default()
        };
        for slot in [0, 65_535] {
            assert_eq!(pack_pose_and_flags(slot, &appearance), Some(slot | flags));
        }
        assert_eq!(pack_pose_and_flags(65_536, &appearance), None);
    }
}

// Use the same writer as Bevy's UniformComponentPlugin. In 0.20.1 it requests
// the entire buffer via write_buffer_with, including retained capacity.
#[expect(
    clippy::print_stdout,
    reason = "Report measured GPU sizes under --nocapture"
)]
fn measure<T: ShaderType + encase::internal::WriteInto>(gpu: &RenderResources, data: &T) {
    let alignment = u64::from(gpu.0.limits().min_uniform_buffer_offset_alignment);
    let size = T::min_size().get();
    let mut buffer = DynamicUniformBuffer::<T>::default();
    let mut capacity = 0;
    // Single character, 266-character grid, unchanged grid, back to one.
    for count in [2_usize, 532, 532, 2] {
        let stride = {
            let mut writer = buffer.get_writer(count, &gpu.0, &gpu.1).unwrap();
            assert_eq!(writer.write(data), 0);
            let stride = u64::from(writer.write(data));
            for i in 2..count {
                assert_eq!(u64::from(writer.write(data)), i as u64 * stride);
            }
            stride
        };
        gpu.1.submit([]);
        assert_eq!(stride, size.next_multiple_of(alignment));
        capacity = capacity.max(count as u64 * stride);
        let bytes = buffer.buffer().unwrap().size();
        assert_eq!(bytes, capacity);
        println!(
            "record={size} draws={count} stride={stride} capacity={bytes} queue_write={bytes}"
        );
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
#[expect(
    clippy::print_stdout,
    reason = "Identify the adapter and its alignment for the audit"
)]
fn character_uniform_gpu_stride_and_capacity() {
    let settings = WgpuSettings::default();
    let gpu = bevy::tasks::block_on(initialize_renderer(
        settings.backends.unwrap(),
        None,
        &settings,
    ));
    println!(
        "adapter={} adapter_alignment={} device_alignment={}",
        gpu.2.name,
        gpu.3.limits().min_uniform_buffer_offset_alignment,
        gpu.0.limits().min_uniform_buffer_offset_alignment
    );
    measure(&gpu, &TransformAndIndices::default());
    measure(&gpu, &UnpackedCharacter::default());
    measure(&gpu, &sample());
}
