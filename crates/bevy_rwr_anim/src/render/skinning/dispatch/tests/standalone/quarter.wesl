// Consumer ABI. Signed quarter units in bytes XYZ, then an unsigned bone.
struct VoxelPoint8 {
    position_and_bone: u32,
    packed_color: u32,
}

fn voxel_position(point: VoxelPoint8) -> vec3<f32> {
    let word = point.position_and_bone;
    let xyz = vec3<u32>(word, word >> 8u, word >> 16u) & vec3<u32>(255u);
    return vec3<f32>(vec3<i32>(xyz ^ vec3<u32>(128u)) - vec3<i32>(128)) * 0.25;
}

fn voxel_bone(point: VoxelPoint8) -> u32 {
    return point.position_and_bone >> 24u;
}
