import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::get_world_from_local;
import bevy_pbr::render::view_transformations::position_world_to_clip;

struct SkinnedUniforms {
    bones: array<mat4x4<f32>, 17>,
    outline_color: vec4<f32>,
    point_size: f32,
    outline_offset: f32,
    outline_mode: u32,
    _pad: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> uniforms: SkinnedUniforms;

struct VertexInput {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) uv_b: vec2<f32>,
    @location(5) color: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vertex(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;

    let bone_idx = min(u32(in.uv_b.x + 0.5), 16u);
    let skinned_local = uniforms.bones[bone_idx] * vec4<f32>(in.position, 1.0);
    let world_from_local = get_world_from_local(in.instance_index);
    let center_world = (world_from_local * skinned_local).xyz;

    let cam_right = view.world_from_view[0].xyz;
    let cam_up = view.world_from_view[1].xyz;
    let cam_back = view.world_from_view[2].xyz;

    let is_outline = uniforms.outline_mode != 0u;
    let size = select(
        uniforms.point_size,
        uniforms.point_size + uniforms.outline_offset * 2.0,
        is_outline,
    );
    let depth_push = select(0.0, uniforms.point_size * 0.9, is_outline);

    let world_pos = center_world
        + (cam_right * in.uv.x + cam_up * in.uv.y) * size
        - cam_back * depth_push;

    out.clip_position = position_world_to_clip(world_pos);
    out.color = select(in.color, uniforms.outline_color, is_outline);
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
