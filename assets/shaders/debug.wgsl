struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vertex(
    @builtin(vertex_index) vertex_index: u32,
    @location(4) point_index: u32,
) -> VertexOutput {
    var out: VertexOutput;
    // Just output a fixed position triangle
    let positions = array<vec3<f32>, 3>(
        vec3<f32>(-0.5, -0.5, 0.0),
        vec3<f32>( 0.5, -0.5, 0.0),
        vec3<f32>( 0.0,  0.5, 0.0),
    );
    let pos = positions[vertex_index % 3];
    out.clip_position = vec4<f32>(pos, 1.0);
    out.color = vec4<f32>(1.0, 0.0, 0.0, 1.0);
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}