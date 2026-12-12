import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::get_world_from_local;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Keep in sync with MAX_BONES in src/components.rs.
const MAX_BONES: u32 = 17u;

struct SkinnedUniforms {
    bones: array<mat4x4<f32>, MAX_BONES>,
    outline_color: vec4<f32>,
    point_size: f32,
    outline_offset: f32,
    outline_mode: u32,
    _pad: f32,
}

struct VoxelPoint {
    position: vec3<f32>,
    packed_color: u32,
    bone_index: u32,
    _padding: array<u32, 3>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> uniforms: SkinnedUniforms;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var<storage, read> voxel_points: array<VoxelPoint>;

struct VertexInput {
    @builtin(instance_index) instance_index: u32,
    @builtin(vertex_index) vertex_index: u32,
    @location(0) position: vec3<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vertex(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;

    let point = voxel_points[in.vertex_index / 4u];
    let bone_idx = min(point.bone_index, MAX_BONES - 1u);
    let skinned_local = uniforms.bones[bone_idx] * vec4<f32>(point.position, 1.0);
    let world_from_local = get_world_from_local(in.instance_index);
    let center_world = (world_from_local * skinned_local).xyz;

    let corners = array<vec2<f32>, 4>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>(0.5, -0.5),
        vec2<f32>(-0.5, 0.5),
        vec2<f32>(0.5, 0.5),
    );
    let corner = corners[in.vertex_index % 4u];

    let cam_right = view.world_from_view[0].xyz;
    let cam_up = view.world_from_view[1].xyz;
    let is_outline = uniforms.outline_mode != 0u;
    let size = select(
        uniforms.point_size,
        uniforms.point_size + uniforms.outline_offset * 2.0,
        is_outline,
    );
    let world_pos = center_world
        + (cam_right * corner.x + cam_up * corner.y) * size;

    out.clip_position = position_world_to_clip(world_pos);
    let packed = point.packed_color;
    let color = vec4<f32>(
        f32(packed & 0xffu),
        f32((packed >> 8u) & 0xffu),
        f32((packed >> 16u) & 0xffu),
        f32((packed >> 24u) & 0xffu),
    ) / 255.0;
    out.color = select(color, uniforms.outline_color, is_outline);
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
