import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;
@if(STATIC_POINTS)
import bevy_animated_pointclouds::shaders::formats::position_colour::{PositionColour, local_position};
import bevy_animated_pointclouds::shaders::formats::voxel8::{VoxelPoint8, voxel_position, voxel_bone};
import bevy_animated_pointclouds::shaders::animation::skinning::skin_position;
import bevy_animated_pointclouds::shaders::common::colour::{constraint_color, use_bone_color, linear_rgba8};

// Match the compact SkinnedVoxels<17> matrix stride.
const MAX_BONES: u32 = 17u;

@if(STATIC_POINTS)
@group(3) @binding(0) var<storage, read> static_points: array<PositionColour>;

@if(!STATIC_POINTS)
@group(3) @binding(0)
var<storage, read> voxel_points: array<VoxelPoint8>;

@if(!POSED_CENTRES && !STATIC_POINTS)
@group(3) @binding(1)
var<storage, read> poses: array<array<mat4x4<f32>, MAX_BONES>>;

@if(POSED_CENTRES)
@group(3) @binding(1) var<storage, read> centres: array<vec4<f32>>;
@if(POSED_CENTRES)
@group(3) @binding(2) var<storage, read> offsets: array<u32>;

const POSE_SLOT_MASK: u32 = 0xffffu;
const BIAS_SHIFT: u32 = 17u;

// Group 2 mirrors GpuCloudInstance in render.rs.
struct GpuCloudInstance {
    world_from_local: mat3x4<f32>,
    packed_outline_color: u32,
    packed_pose_palette_bias: u32,
    point_offset: u32,
    packed_widths: u32,
}

@group(2) @binding(0) var<storage, read> cloud_instances: array<GpuCloudInstance>;

// Only the compacted probe draw adds this per-view table. Each character's
// reserved range starts at the same offset as its posed centres.
@if(COMPACTED_POINTS)
@group(2) @binding(3) var<storage, read> remap: array<u32>;

// With a zero base vertex, the shared index buffer supplies the packed point index and corner.
struct VertexInput {
    @if(CAMERA_DITHER) @location(0) coverage: f32,
    @builtin(vertex_index) packed_point_index_and_corner: u32,
    @builtin(instance_index) instance_index: u32,
}

struct VertexOutput {
    @if(CAMERA_DITHER) @location(2) @interpolate(flat) coverage: f32,
    @builtin(position) clip_position: vec4<f32>,
    @if(!STANDARD_OWNER) @location(0) color: vec4<f32>,
    @if(STANDARD_OWNER) @location(0) @interpolate(flat) color: vec4<f32>,
    @if(VISIBILITY_PROBE || SURFACE_OWNER || STANDARD_OWNER)
    @location(1) @interpolate(flat) owner: u32,
}

@vertex
fn vertex(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    @if(CAMERA_DITHER)
    out.coverage = in.coverage;

    // The low bit selects the layer within the character's two-instance draw.
    let slot = in.instance_index >> 1u;
    let cloud = cloud_instances[slot];
    let is_outline = (in.instance_index & 1u) != 0u;
    // Remap only the ordinal. Both layers keep the original corner and
    // address the same model-local point for colour, position and owner ID.
    @if(POSED_CENTRES)
    let centre_offset = offsets[slot] & 0x7fffffffu;
    let ordinal = in.packed_point_index_and_corner >> 2u;
    @if(COMPACTED_POINTS)
    let local_point = remap[centre_offset + ordinal];
    @if(!COMPACTED_POINTS)
    let local_point = ordinal;
    @if(STATIC_POINTS)
    let point = static_points[cloud.point_offset + local_point];
    @if(STATIC_POINTS)
    let skinned_local = local_position(point);
    @if(STATIC_POINTS)
    let bone_idx = 0u;
    @if(STATIC_POINTS)
    let colour = point.colour;
    @if(!STATIC_POINTS)
    var address = cloud.point_offset + local_point;
    // The common posed draw reads only colour for static records. The
    // second 8-byte pair holds z and RGBA. No bone lookup is required.
    @if(MIXED_CENTRES)
    if (offsets[slot] & 0x80000000u) != 0u {
        address = 2u * address + 1u;
    }
    @if(!STATIC_POINTS)
    let point = voxel_points[address];
    let corner = in.packed_point_index_and_corner & 3u;
    let quad_corner = vec2<f32>(f32(corner & 1u), f32(corner >> 1u)) - vec2<f32>(0.5);
    @if(!STATIC_POINTS)
    let colour = point.packed_color;
    @if(!STATIC_POINTS)
    let bone_idx = voxel_bone(point);
    let packed_pose = cloud.packed_pose_palette_bias;
    @if(!POSED_CENTRES && !STATIC_POINTS)
    let skinned_local = skin_position(voxel_position(point), poses[packed_pose & POSE_SLOT_MASK][bone_idx]);
    @if(POSED_CENTRES)
    let skinned_local = centres[centre_offset + local_point];
    // Apply the character transform after skinning so grid instances stay separate.
    // Each column stores one affine row. The homogeneous w carries translation.
    let center_world = skinned_local * cloud.world_from_local;

    let cam_right = view.world_from_view[0].xyz;
    let cam_up = view.world_from_view[1].xyz;
    let widths = unpack2x16float(cloud.packed_widths);
    // Width in tenths preserves the default 1.5 and 1.9 after unpacking.
    // A transparent Classic layer must not win depth, even during a fade.
    let outline_width = select(0., widths.y, (cloud.packed_outline_color >> 24u) != 0u);
    let width = select(widths.x, outline_width, is_outline) * 0.1;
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
    let packed = select(colour, cloud.packed_outline_color, is_outline);
    out.color = linear_rgba8(packed);
    if !is_outline && use_bone_color(packed_pose) {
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
    // The upper half identifies the draw. Keep the original local point
    // through compaction. Slot 65535 is reserved by the admission check.
    @if(STANDARD_OWNER)
    out.owner = ((slot + 1u) << 16u) | local_point;
    @if(VISIBILITY_PROBE)
    out.owner = 1u + (slot << 15u) + (local_point << 1u) + (in.instance_index & 1u);
    // One selected character per private surface. Zero means empty. The
    // remaining bits identify the original point and main (0) or outline (1).
    // Both layers still address the same unbiased posed centre for fading.
    @if(SURFACE_OWNER)
    out.owner = 1u + (local_point << 1u) + (in.instance_index & 1u);
    return out;
}

@if(STANDARD_OWNER)
struct StandardSample {
    @location(0) owner: u32,
    @location(1) rgba: u32,
}

@if(STANDARD_OWNER)
@fragment
fn standard_fragment(in: VertexOutput) -> StandardSample {
    // Match candidate::body_colour including half-byte palette entries.
    let rgba = vec4<u32>(clamp(in.color, vec4<f32>(0.), vec4<f32>(1.)) * 255.0 + 0.5);
    return StandardSample(in.owner, rgba.x | (rgba.y << 8u) | (rgba.z << 16u) | (rgba.w << 24u));
}

// All depths of a character and its outline test the same physical pixel.
// A discarded foreground sample must also discard the voxels behind it.
@if(CAMERA_DITHER)
fn bayer_threshold(position: vec2<f32>) -> f32 {
    let ranks = array<u32, 16>(
         0u,  8u,  2u, 10u,
        12u,  4u, 14u,  6u,
         3u, 11u,  1u,  9u,
        15u,  7u, 13u,  5u
    );
    let pixel = vec2<u32>(position) & vec2<u32>(3u);
    return (f32(ranks[pixel.y * 4u + pixel.x]) + 0.5) / 16.0;
}

@if(!SURFACE_OWNER && !STANDARD_OWNER)
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    @if(CAMERA_DITHER)
    if in.coverage < bayer_threshold(in.clip_position.xy) {
        discard;
    }
    return in.color;
}

// Opacity is applied later. Even a transparent winner must hide its interior.
@if(SURFACE_OWNER)
@fragment
fn surface_fragment(in: VertexOutput) -> @location(0) u32 {
    return in.owner;
}
