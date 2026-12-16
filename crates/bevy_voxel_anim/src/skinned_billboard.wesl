import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Keep in sync with bevy_rwr_assets::MAX_BONES.
const MAX_BONES: u32 = 17u;

// Binding 0 mirrors SkinnedUniforms in material.rs.
// The two materials have distinct outline settings and the same skin matrices.
struct SkinnedUniforms {
    outline_color: vec4<f32>,
    point_size: f32,
    outline_offset: f32,
    outline_mode: u32,
    bone_color_mode: u32,
    outline_depth_offset: f32,
}

// Binding 1 mirrors VoxelGpuPoint in point_buffer.rs.
// Each 8-byte record stores biased XYZ (9 bits each), a 5-bit bone
// index and linear RGBA with red in the low byte.
struct VoxelPoint {
    position_and_bone: u32,
    packed_color: u32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> uniforms: SkinnedUniforms;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var<storage, read> voxel_points: array<VoxelPoint>;

// Binding 2 is shared by both passes. Each character has its own row.
@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var<storage, read> poses: array<array<mat4x4<f32>, MAX_BONES>>;

struct Character {
    world_from_local: mat4x4<f32>,
    pose_slot: u32,
    point_offset: u32,
}

@group(2) @binding(0) var<uniform> character: Character;

// With a zero base vertex, the shared index buffer supplies the packed point index and corner.
struct VertexInput {
    @builtin(vertex_index) packed_point_index_and_corner: u32,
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

@vertex
fn vertex(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;

    let point = voxel_points[character.point_offset + (in.packed_point_index_and_corner >> 2u)];
    let corner = in.packed_point_index_and_corner & 3u;
    let quad_corner = vec2<f32>(f32(corner & 1u), f32(corner >> 1u)) - vec2<f32>(0.5);
    let word = point.position_and_bone;
    let xyz = vec3<u32>(word, word >> 9u, word >> 18u) & vec3<u32>(511u);
    let position = vec3<f32>(xyz) - vec3<f32>(256.0);
    let bone_idx = word >> 27u;
    let slot = character.pose_slot;
    let bone = poses[slot][bone_idx];
    let skinned_local = bone * vec4<f32>(position, 1.0);
    // Apply the character transform after skinning so grid instances stay separate.
    let world_from_local = character.world_from_local;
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
        + (cam_right * quad_corner.x + cam_up * quad_corner.y) * size;

    let clip = position_world_to_clip(world_pos);
    out.clip_position = clip;
    // Preserve the original silhouette and clipping. Moving the entire quad
    // would shrink it and shift it towards the centre of a perspective view.
    let bias = max(uniforms.outline_depth_offset, 0.0);
    if is_outline && bias > 0.0 && clip.w > 0.0 && clip.z >= 0.0 && clip.z <= clip.w {
        let forward = -view.world_from_view[2].xyz;
        let biased = position_world_to_clip(world_pos + forward * bias);
        if biased.w > 0.0 {
            // Reverse Z decreases with distance. Stop at the far plane.
            out.clip_position.z = clamp((biased.z / biased.w) * clip.w, 0.0, clip.z);
        }
    }
    let packed = point.packed_color;
    let color = vec4<f32>(
        f32(packed & 0xffu),
        f32((packed >> 8u) & 0xffu),
        f32((packed >> 16u) & 0xffu),
        f32((packed >> 24u) & 0xffu),
    ) / 255.0;
    var debug_color = color;
    if uniforms.bone_color_mode != 0u {
        debug_color = constraint_color(bone_idx);
    }
    out.color = select(debug_color, uniforms.outline_color, is_outline);
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
