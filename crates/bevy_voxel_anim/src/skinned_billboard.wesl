import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;

// Keep in sync with bevy_rwr_assets::MAX_BONES.
const MAX_BONES: u32 = 17u;

// Binding 0 mirrors VoxelGpuPoint in point_buffer.rs.
// Each 8-byte record stores biased XYZ (9 bits each), a 5-bit bone
// index and linear RGBA with red in the low byte.
struct VoxelPoint {
    position_and_bone: u32,
    packed_color: u32,
}

@group(3) @binding(0)
var<storage, read> voxel_points: array<VoxelPoint>;

@if(!POSED_CENTRES)
@group(3) @binding(1)
var<storage, read> poses: array<array<mat4x4<f32>, MAX_BONES>>;

@if(POSED_CENTRES)
@group(3) @binding(1) var<storage, read> centres: array<vec4<f32>>;
@if(POSED_CENTRES)
@group(3) @binding(2) var<storage, read> offsets: array<u32>;

const POSE_SLOT_MASK: u32 = 0xffffu;
const FLAG_BONE_COLOR: u32 = 1u << 16u;
const BIAS_SHIFT: u32 = 17u;

// Group 2 mirrors Character in render.rs.
struct Character {
    world_from_local: mat3x4<f32>,
    packed_outline_color: u32,
    packed_pose_palette_bias: u32,
    point_offset: u32,
    packed_widths: u32,
}

@group(2) @binding(0) var<storage, read> characters: array<Character>;

// Only the compacted probe draw adds this per-view table. Each character's
// reserved range starts at the same offset as its posed centres.
@if(COMPACTED_POINTS)
@group(2) @binding(3) var<storage, read> remap: array<u32>;

// With a zero base vertex, the shared index buffer supplies the packed point index and corner.
struct VertexInput {
    @builtin(vertex_index) packed_point_index_and_corner: u32,
    @builtin(instance_index) instance_index: u32,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @if(VISIBILITY_PROBE || SURFACE_OWNER)
    @location(1) @interpolate(flat) owner: u32,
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

    // The low bit selects the layer within the character's two-instance draw.
    let slot = in.instance_index >> 1u;
    let character = characters[slot];
    let is_outline = (in.instance_index & 1u) != 0u;
    // Remap only the ordinal. Both layers keep the original corner and
    // address the same model-local point for colour, position and owner ID.
    let ordinal = in.packed_point_index_and_corner >> 2u;
    @if(COMPACTED_POINTS)
    let local_point = remap[offsets[slot] + ordinal];
    @if(!COMPACTED_POINTS)
    let local_point = ordinal;
    let point = voxel_points[character.point_offset + local_point];
    let corner = in.packed_point_index_and_corner & 3u;
    let quad_corner = vec2<f32>(f32(corner & 1u), f32(corner >> 1u)) - vec2<f32>(0.5);
    let word = point.position_and_bone;
    let bone_idx = word >> 27u;
    let packed_pose = character.packed_pose_palette_bias;
    @if(!POSED_CENTRES)
    let skinned_local = skin(word, packed_pose & POSE_SLOT_MASK);
    @if(POSED_CENTRES)
    let skinned_local = centres[offsets[slot] + local_point];
    // Apply the character transform after skinning so grid instances stay separate.
    // Each column stores one affine row. The homogeneous w carries translation.
    let center_world = skinned_local * character.world_from_local;

    let cam_right = view.world_from_view[0].xyz;
    let cam_up = view.world_from_view[1].xyz;
    let widths = unpack2x16float(character.packed_widths);
    // Width in tenths preserves the default 1.5 and 1.9 after unpacking.
    let width = select(widths.x, widths.y, is_outline) * 0.1;
    let world_pos = center_world
        + (cam_right * quad_corner.x + cam_up * quad_corner.y) * width;

    let clip = position_world_to_clip(world_pos);
    out.clip_position = clip;
    // Preserve the original silhouette and clipping. Moving the entire quad
    // would shrink it and shift it towards the centre of a perspective view.
    // The logical shift restores the zero sign bit of the non-negative binary16 bias.
    let bias = unpack2x16float(packed_pose >> BIAS_SHIFT).x;
    if is_outline && bias > 0.0 && clip.w > 0.0 && clip.z >= 0.0 && clip.z <= clip.w {
        let forward = -view.world_from_view[2].xyz;
        let biased = position_world_to_clip(world_pos + forward * bias);
        if biased.w > 0.0 {
            // Reverse Z decreases with distance. Stop at the far plane.
            out.clip_position.z = clamp((biased.z / biased.w) * clip.w, 0.0, clip.z);
        }
    }
    // Points and outlines use the same linear RGBA8 encoding.
    let packed = select(point.packed_color, character.packed_outline_color, is_outline);
    out.color = vec4<f32>(
        f32(packed & 0xffu),
        f32((packed >> 8u) & 0xffu),
        f32((packed >> 16u) & 0xffu),
        f32((packed >> 24u) & 0xffu),
    ) / 255.0;
    if !is_outline && (packed_pose & FLAG_BONE_COLOR) != 0u {
        out.color = constraint_color(bone_idx);
    }
    // Colour by original local index so surviving points keep their colour
    // when the compacted prefix changes. Darken the matching outline.
    @if(RETAINED_POINTS)
    out.color = vec4<f32>(constraint_color(local_point % 17u).rgb *
        select(1.0, 0.28, is_outline), 1.0);
    // Diagnostic camera depth, including outline bias. Compress distance
    // logarithmically to show close characters and the far grid together.
    @if(POINT_DEPTH)
    let distance_to_layer = view.clip_from_view[3].z * clip.w / max(out.clip_position.z, 1e-8);
    @if(POINT_DEPTH)
    out.color = vec4<f32>(vec3<f32>(clamp(1.0 - log2(1.0 + max(distance_to_layer, 0.0)) / 14.0, 0.0, 1.0)), 1.0);
    @if(VISIBILITY_PROBE)
    out.owner = 1u + (slot << 15u) + (local_point << 1u) + (in.instance_index & 1u);
    // One selected character per private surface. Zero means empty. The
    // remaining bits identify the original point and main (0) or outline (1).
    // Both layers still address the same unbiased posed centre for fading.
    @if(SURFACE_OWNER)
    out.owner = 1u + (local_point << 1u) + (in.instance_index & 1u);
    return out;
}

@if(!POSED_CENTRES)
fn skin(word: u32, slot: u32) -> vec4<f32> {
    let xyz = vec3<u32>(word, word >> 9u, word >> 18u) & vec3<u32>(511u);
    let position = vec3<f32>(xyz) - vec3<f32>(256.0);
    return poses[slot][word >> 27u] * vec4<f32>(position, 1.0);
}

@if(!SURFACE_OWNER)
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}

// Opacity is applied later. Even a transparent winner must hide its interior.
@if(SURFACE_OWNER)
@fragment
fn surface_fragment(in: VertexOutput) -> @location(0) u32 {
    return in.owner;
}
