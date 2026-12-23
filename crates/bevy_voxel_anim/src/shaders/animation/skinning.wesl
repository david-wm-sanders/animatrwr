// Each RWR point has one rigid binding. The caller selects its pose and bone.
fn skin_position(position: vec3<f32>, bone: mat4x4<f32>) -> vec4<f32> {
    return bone * vec4<f32>(position, 1.0);
}
