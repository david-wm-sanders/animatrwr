// First word of the 8-byte VoxelGpuPoint. Keep buffer bindings with the caller.
fn voxel_position(word: u32) -> vec3<f32> {
    let xyz = vec3<u32>(word, word >> 9u, word >> 18u) & vec3<u32>(511u);
    return vec3<f32>(xyz) - vec3<f32>(256.0);
}

fn voxel_bone(word: u32) -> u32 {
    return word >> 27u;
}
