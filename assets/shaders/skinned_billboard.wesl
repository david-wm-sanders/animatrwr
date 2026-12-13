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
    debug_color_mode: u32,
    _pad: u32,
}

struct VoxelPoint {
    position: vec4<f32>,
    packed_color: u32,
    bone_index: u32,
    _padding: array<u32, 2>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> uniforms: SkinnedUniforms;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var<storage, read> voxel_points: array<VoxelPoint>;

struct VertexInput {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) point_index: u32,
    @location(2) quad_corner: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

fn constraint_color(index: u32) -> vec4<f32> {
    switch index {
        case 0u: { return vec4<f32>(1.0, 0.2, 0.2, 1.0); }
        case 1u: { return vec4<f32>(1.0, 0.55, 0.1, 1.0); }
        case 2u: { return vec4<f32>(1.0, 0.9, 0.1, 1.0); }
        case 3u: { return vec4<f32>(0.55, 1.0, 0.15, 1.0); }
        case 4u: { return vec4<f32>(0.1, 1.0, 0.4, 1.0); }
        case 5u: { return vec4<f32>(0.1, 1.0, 0.9, 1.0); }
        case 6u: { return vec4<f32>(0.1, 0.65, 1.0, 1.0); }
        case 7u: { return vec4<f32>(0.25, 0.3, 1.0, 1.0); }
        case 8u: { return vec4<f32>(0.6, 0.25, 1.0, 1.0); }
        case 9u: { return vec4<f32>(1.0, 0.2, 0.85, 1.0); }
        case 10u: { return vec4<f32>(0.9, 0.5, 0.6, 1.0); }
        case 11u: { return vec4<f32>(0.65, 0.75, 0.85, 1.0); }
        case 12u: { return vec4<f32>(0.7, 0.45, 0.2, 1.0); }
        case 13u: { return vec4<f32>(0.45, 0.8, 0.25, 1.0); }
        case 14u: { return vec4<f32>(0.2, 0.7, 0.75, 1.0); }
        case 15u: { return vec4<f32>(0.35, 0.45, 0.85, 1.0); }
        default: { return vec4<f32>(1.0, 1.0, 1.0, 1.0); }
    }
}

fn point_index_color(index: u32) -> vec4<f32> {
    // Diagnostic mode: derive color from the point index independently of the
    // storage record's color and bone index.
    let hash = index * 1664525u + 1013904223u;
    return vec4<f32>(
        f32(hash & 0xffu),
        f32((hash >> 8u) & 0xffu),
        f32((hash >> 16u) & 0xffu),
        255.0,
    ) / 255.0;
}

@vertex
fn vertex(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;

    let point = voxel_points[in.point_index];
    let bone_idx = min(point.bone_index, MAX_BONES - 1u);
    let point_position = select(
        point.position.xyz,
        in.position,
        uniforms.debug_color_mode == 4u,
    );
    let skinned_local = uniforms.bones[bone_idx] * vec4<f32>(point_position, 1.0);
    let world_from_local = get_world_from_local(in.instance_index);
    let center_world = (world_from_local * skinned_local).xyz;

    let cam_right = view.world_from_view[0].xyz;
    let cam_up = view.world_from_view[1].xyz;
    let is_outline = uniforms.outline_mode != 0u;
    let size = select(
        uniforms.point_size,
        uniforms.point_size + uniforms.outline_offset * 2.0,
        is_outline,
    );
    let world_pos = center_world
        + (cam_right * in.quad_corner.x + cam_up * in.quad_corner.y) * size;

    out.clip_position = position_world_to_clip(world_pos);
    let packed = point.packed_color;
    let color = vec4<f32>(
        f32(packed & 0xffu),
        f32((packed >> 8u) & 0xffu),
        f32((packed >> 16u) & 0xffu),
        f32((packed >> 24u) & 0xffu),
    ) / 255.0;
    var debug_color = color;
    if uniforms.debug_color_mode == 1u {
        debug_color = vec4<f32>(1.0);
    } else if uniforms.debug_color_mode == 2u {
        debug_color = constraint_color(point.bone_index);
    } else if uniforms.debug_color_mode == 3u || uniforms.debug_color_mode == 4u {
        debug_color = point_index_color(in.point_index);
    }
    out.color = select(debug_color, uniforms.outline_color, is_outline);
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
