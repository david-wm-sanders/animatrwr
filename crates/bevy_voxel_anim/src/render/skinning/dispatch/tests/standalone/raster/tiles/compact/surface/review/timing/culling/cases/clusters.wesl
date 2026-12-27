// One group per rigid cluster. The job list starts with the shared
// skinning union, followed by each camera's draws. A masked job keeps
// its original slot. A compact list contains only surviving jobs.
import bevy_voxel_anim::shaders::raster::footprint::draw;
import bevy_voxel_anim::shaders::raster::candidate::{Candidate, points, project_candidate};
import bevy_voxel_anim::shaders::formats::voxel8::{voxel_position, voxel_bone};
import bevy_voxel_anim::shaders::animation::skinning::skin_position;

@group(0) @binding(3) var<storage, read_write> records: array<Candidate>;
@group(0) @binding(4) var<storage, read> poses: array<array<mat4x4<f32>, 17>>;
@group(0) @binding(5) var<storage, read> jobs: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read> starts: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read_write> staged: array<vec4<f32>>;
@group(0) @binding(8) var<storage, read> spans: array<vec2<u32>>;
@group(0) @binding(9) var<storage, read> ids: array<u32>;
@group(0) @binding(10) var<storage, read> mask: array<u32>;

fn hidden(index: u32) -> bool {
    @if(MASK) { return (mask[index / 32u] & (1u << (index % 32u))) == 0u; }
    @if(!MASK) { return false; }
}

// Specialise GROUP_SIZE to the same width as the CPU partition.
// The final cluster of each bone can be short.
@compute @workgroup_size(GROUP_SIZE)
fn skin_clusters(@builtin(workgroup_id) group: vec3<u32>,
                 @builtin(local_invocation_index) lane: u32) {
    if hidden(group.x) { return; }
    let job = jobs[group.x];
    let span = spans[job.x];
    if lane >= span.y { return; }
    let i = ids[span.x + lane];
    let start = starts[job.y];
    let p = points[start.x + i];
    staged[start.y + i] = skin_position(voxel_position(p), poses[job.y][voxel_bone(p)]);
}

@compute @workgroup_size(GROUP_SIZE)
fn project_clusters(@builtin(workgroup_id) group: vec3<u32>,
                    @builtin(local_invocation_index) lane: u32) {
    let index = draw.phase + group.x;
    if hidden(index) { return; }
    let span = spans[jobs[index].x];
    if lane >= span.y { return; }
    // Write the original rank, including layer, even after Morton sorting.
    let i = ids[span.x + lane];
    records[draw.rank_start + group.y * draw.count + i] = project_candidate(i, group.y);
}
