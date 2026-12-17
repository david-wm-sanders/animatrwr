use super::{Character, SkinnedUniforms};
use bevy::{
    math::{Affine3, Affine3Ext},
    prelude::*,
    render::{
        render_resource::{DynamicUniformBuffer, ShaderType, encase},
        renderer::initialize_renderer,
        settings::{RenderResources, WgpuSettings},
    },
};
use half::f16;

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

// Pre-6A.3 reference before compacting the transform and dimensions.
#[derive(Default, ShaderType)]
struct FullMatrixCharacter {
    world_from_local: Mat4,
    packed_outline_color: u32,
    packed_pose_and_flags: u32,
    point_offset: u32,
    billboard_width: f32,
    outline_depth_offset: f32,
}

fn sample() -> Character {
    Character::new(
        &GlobalTransform::from_translation(Vec3::new(-3., 2., 7.)),
        7,
        91,
        &SkinnedUniforms {
            bone_color_mode: 1,
            ..default()
        },
        &SkinnedUniforms {
            outline_mode: 1,
            outline_color: Vec4::new(0.25, 0.5, 0.75, 1.0),
            outline_offset: 0.25,
            ..default()
        },
    )
    .unwrap()
}

#[test]
fn character_layout_matches_shader_offsets() {
    assert_eq!(TransformAndIndices::min_size().get(), 80);
    assert_eq!(UnpackedCharacter::min_size().get(), 112);
    assert_eq!(FullMatrixCharacter::min_size().get(), 96);
    assert_eq!(Character::min_size().get(), 64);
    let mut buffer = encase::UniformBuffer::new(Vec::<u8>::new());
    let data = sample();
    buffer.write(&data).unwrap();
    let bytes = buffer.into_inner();
    assert_eq!(bytes.len(), 64);
    assert_eq!(&bytes[..48], bytemuck::bytes_of(&data.world_from_local));
    assert_eq!(&bytes[48..52], &[64, 128, 191, 255]);
    assert_eq!(&bytes[52..56], &0x8201_0007u32.to_le_bytes());
    assert_eq!(&bytes[56..60], &91u32.to_le_bytes());
    assert_eq!(&bytes[60..64], &0x4d00_4b80u32.to_le_bytes());
}

#[test]
fn affine_rows_preserve_translation_reflection_and_hierarchy_shear() {
    let parent =
        GlobalTransform::from(Transform::from_xyz(7., -1., 3.).with_scale(Vec3::new(-2., 3., 0.5)));
    let child = Transform::from_xyz(-2., 0., 1.).with_rotation(Quat::from_rotation_y(0.7));
    for world in [
        GlobalTransform::IDENTITY,
        parent,
        GlobalTransform::from(child),
        parent * child,
    ] {
        let [x, y, z] = Affine3::from(world.affine()).to_transpose();
        for point in [
            Vec3::ZERO,
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1., -3., 5.),
        ] {
            let p = point.extend(1.);
            let shader = Vec3::new(p.dot(x), p.dot(y), p.dot(z));
            assert!(shader.abs_diff_eq(world.transform_point(point), 1e-5));
        }
    }
}

#[test]
fn dimensions_stay_finite_and_ignore_unused_main_pass_settings() {
    let mut appearance = SkinnedUniforms {
        outline_depth_offset: f32::NAN,
        outline_offset: f32::NAN,
        ..default()
    };
    assert_eq!(appearance.dimensions().unwrap().bias.to_bits(), 0);
    appearance.outline_mode = 1;
    assert!(appearance.dimensions().is_err());
    appearance.outline_offset = 0.;
    assert!(appearance.dimensions().is_err());
    appearance.outline_depth_offset = -1.;
    appearance.point_size = f32::MIN_POSITIVE;
    let minimum = appearance.dimensions().unwrap();
    assert_eq!(minimum.packed_widths(&minimum), 0x0400_0400);
    assert_eq!(minimum.bias.to_bits(), 0);
    appearance.point_size = f32::MAX;
    appearance.outline_depth_offset = f32::MAX;
    let maximum = appearance.dimensions().unwrap();
    assert_eq!(maximum.packed_widths(&maximum), 0x7bff_7bff);
    assert_eq!(maximum.bias, f16::MAX);
    for width in [0., -1., f32::NAN, f32::INFINITY] {
        appearance.point_size = width;
        assert!(appearance.dimensions().is_err());
    }
}

#[test]
fn packed_layers_match_individual_widths_and_preserve_all_pose_bits() {
    for (size, edge_size, offset) in [(1.5, 1.5, 0.2), (4., 2., 0.5), (0.333, 1.876, 0.123)] {
        for palette in [0, 1] {
            let main = SkinnedUniforms {
                point_size: size,
                bone_color_mode: palette,
                ..default()
            };
            let outline = SkinnedUniforms {
                outline_mode: 1,
                point_size: edge_size,
                outline_offset: offset,
                ..default()
            };
            let pack = |slot| Character::new(&GlobalTransform::IDENTITY, slot, 0, &main, &outline);
            for slot in [0, 65_535] {
                let data = pack(slot).unwrap();
                assert_eq!(data.packed_pose_palette_bias & 0xffff, slot);
                assert_eq!((data.packed_pose_palette_bias >> 16) & 1, palette);
                let bits = data.packed_widths.to_le_bytes();
                for (layer, bytes) in [main, outline].iter().zip(bits.chunks_exact(2)) {
                    let decoded = f16::from_le_bytes(bytes.try_into().unwrap()).to_f32() * 0.1;
                    assert_eq!(
                        decoded.to_bits(),
                        layer.dimensions().unwrap().width().to_bits()
                    );
                }
            }
            assert!(pack(65_536).is_none());
        }
    }
}

#[test]
fn bias_round_trips_without_the_sign_bit() {
    let main = SkinnedUniforms {
        bone_color_mode: 1,
        ..default()
    };
    let pack = |outline_depth_offset| {
        let outline = SkinnedUniforms {
            outline_mode: 1,
            outline_depth_offset,
            ..default()
        };
        Character::new(&GlobalTransform::IDENTITY, 65_535, 0, &main, &outline)
            .map(|data| data.packed_pose_palette_bias)
    };
    for bits in 0..=f16::MAX.to_bits() {
        let word = pack(f16::from_bits(bits).to_f32()).unwrap();
        assert_eq!(word & 0x1_ffff, 0x1_ffff);
        assert_eq!(word >> 17, u32::from(bits));
    }
    for bias in [-0.0, 0.0, -2.5] {
        assert_eq!(pack(bias), Some(0x1_ffff));
    }
    assert_eq!(pack(f32::MAX), pack(65_504.));
    for bias in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(pack(bias).is_none());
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
    measure(&gpu, &FullMatrixCharacter::default());
    measure(&gpu, &sample());
}
