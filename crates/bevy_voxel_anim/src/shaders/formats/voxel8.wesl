// Mirrors Rust VoxelPoint8. Eight bytes per point, with linear red in the low byte.
struct VoxelPoint8 {
    position_and_bone: u32,
    packed_color: u32,
}

fn voxel_position(point: VoxelPoint8) -> vec3<f32> {
    let word = point.position_and_bone;
    let xyz = vec3<u32>(word, word >> 9u, word >> 18u) & vec3<u32>(511u);
    return vec3<f32>(xyz) - vec3<f32>(256.0);
}

fn voxel_bone(point: VoxelPoint8) -> u32 {
    return point.position_and_bone >> 27u;
}
