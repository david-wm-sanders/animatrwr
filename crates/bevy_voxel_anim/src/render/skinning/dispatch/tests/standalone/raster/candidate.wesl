import bevy_voxel_anim::trial::footprint::{draw, project_square, Square};
import bevy_voxel_anim::shaders::formats::voxel8::{VoxelPoint8, voxel_bone};
import bevy_voxel_anim::shaders::common::colour::{constraint_color, use_bone_color};

struct Candidate {
    lo: vec2<u32>,
    hi: vec2<u32>,
    depth: u32,
    color: u32,
}

@group(0) @binding(2) var<storage, read> points: array<VoxelPoint8>;

fn project_candidate(i: u32, layer: u32) -> Candidate {
    return colour_square(i, layer, project_square(i, layer));
}

fn colour_square(i: u32, layer: u32, b: Square) -> Candidate {
    if any(b.hi <= b.lo) { return Candidate(); }
    let point = points[draw.point_start + i];
    var color = point.packed_color;
    if use_bone_color(draw.flags) {
        color = pack4x8unorm(constraint_color(voxel_bone(point)));
    }
    return Candidate(b.lo, b.hi, b.depth, select(color, draw.outline_color, layer == 1u));
}
