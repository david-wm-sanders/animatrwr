import bevy_voxel_anim::shaders::raster::footprint::{draw, project_square, Square};
import bevy_voxel_anim::shaders::formats::voxel8::{VoxelPoint8, voxel_position, voxel_bone};
import bevy_voxel_anim::shaders::animation::skinning::skin_position;
import bevy_voxel_anim::shaders::common::colour::{constraint_color, use_bone_color};

struct Candidate {
    lo: vec2<u32>,
    hi: vec2<u32>,
    depth: u32,
    color: u32,
}

@group(0) @binding(2) var<storage, read> points: array<VoxelPoint8>;

// Binding 14 is free in both the direct and tiled layouts. The pose page
// belongs to this draw. No centre input is needed for fused projection.
@group(0) @binding(14) var<storage, read> poses: array<mat4x4<f32>>;

fn posed(i: u32) -> vec4<f32> {
    let p = points[draw.point_start + i];
    return skin_position(voxel_position(p), poses[voxel_bone(p)]);
}

fn project_candidate(i: u32, layer: u32) -> Candidate {
    return colour_square(i, layer, project_square(i, layer));
}

fn colour_square(i: u32, layer: u32, b: Square) -> Candidate {
    if any(b.hi <= b.lo) { return Candidate(); }
    return Candidate(b.lo, b.hi, b.depth, point_colour(i, layer));
}

fn body_colour(point: VoxelPoint8, palette: bool) -> u32 {
    if !palette { return point.packed_color; }
    // Mirror the CPU's positive half-up rounding at byte boundaries.
    // The palette includes half steps such as 0.9 * 255 = 229.5.
    let rgba = vec4<u32>(constraint_color(voxel_bone(point)) * 255.0 + 0.5);
    return rgba.x | (rgba.y << 8u) | (rgba.z << 16u) | (rgba.w << 24u);
}

fn point_colour(i: u32, layer: u32) -> u32 {
    let color = body_colour(points[draw.point_start + i], use_bone_color(draw.flags));
    return select(color, draw.outline_color, layer == 1u);
}
