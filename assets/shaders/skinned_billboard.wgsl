#import bevy_pbr::view_bindings::view
#import bevy_pbr::mesh_functions::get_world_from_local

struct PointVertex {
    position: vec4<f32>,
    normal: vec4<f32>,
    color: vec4<f32>,
    bone_index: u32,
}

@group(2) @binding(11) var<storage, read> point_cloud: array<PointVertex>;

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
    let point = point_cloud[point_index];
    let world_from_local = get_world_from_local(0u);
    let world_pos = world_from_local * vec4<f32>(point.position.xyz, 1.0);
    out.clip_position = view.projection * view.view * world_pos;
    out.color = vec4<f32>(1.0, 0.0, 0.0, 1.0);
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}