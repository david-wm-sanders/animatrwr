// Standalone 7B. One 32-lane group tests the occupied sticks of one
// surviving character for one view. Row zero is the shared skinning union.
// Each subsequent row is independent, including frozen or disjoint views.
import bevy_voxel_anim::shaders::raster::footprint::draw;
import bevy_voxel_anim::shaders::raster::candidate::{Candidate, points, project_candidate};
import bevy_voxel_anim::shaders::formats::voxel8::{voxel_position, voxel_bone};
import bevy_voxel_anim::shaders::animation::skinning::skin_position;

const BONES = 17u;
struct Box {
    centre: vec4<f32>,
    extent: vec4<f32>,
}
struct Test {
    slot: u32,
    view: u32,
    occupied: u32,
    active_planes: u32,
    // xyz is the depth shift. The billboard half diagonal is in world units.
    shift_radius: vec4<f32>,
}
@group(0) @binding(4) var<storage, read> poses: array<array<mat4x4<f32>, BONES>>;
@group(0) @binding(10) var<storage, read> planes: array<array<vec4<f32>, 5>>;
@group(0) @binding(11) var<storage, read> worlds: array<mat4x4<f32>>;
@group(0) @binding(12) var<storage, read> boxes: array<array<Box, BONES>>;
@group(0) @binding(13) var<storage, read> tests: array<Test>;
@group(0) @binding(14) var<storage, read_write> result: array<atomic<u32>>;

@compute @workgroup_size(32)
fn test_bones(@builtin(workgroup_id) group: vec3<u32>,
              @builtin(local_invocation_index) bone: u32) {
    let job = tests[group.x];
    let bit = 1u << bone;
    if (job.occupied & bit) == 0u { return; }
    let local = boxes[job.slot][bone];
    let m = worlds[job.slot] * poses[job.slot][bone];
    let centre = m * local.centre;
    let axes = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
    var remaining = job.active_planes;
    while remaining != 0u {
        let i = firstTrailingBit(remaining);
        remaining &= remaining - 1u;
        let plane = planes[job.view][i];
        // Project all three oriented half axes onto the normal. Cover
        // both Classic layers and retain tangencies and uncertain bounds.
        let extent = dot(abs(plane.xyz * axes), local.extent.xyz);
        let shift = max(0.0, dot(plane.xyz, job.shift_radius.xyz));
        if dot(plane, centre) + extent + job.shift_radius.w + shift < -0.001 { return; }
    }
    let row = (job.view + 1u) * arrayLength(&worlds);
    atomicOr(&result[row + job.slot], bit);
    atomicOr(&result[job.slot], bit);
}

// Separate passes consume the completed masks. A lane probe reads the
// packed point to learn its bone. A range group can reject the whole
// bone before reading a point. Original local IDs preserve depth ties.
@group(0) @binding(5) var<storage, read> masks: array<u32>;
@group(0) @binding(6) var<storage, read> jobs: array<vec4<u32>>;
@group(0) @binding(7) var<storage, read_write> staged: array<vec4<f32>>;
@group(0) @binding(8) var<storage, read> spans: array<array<vec2<u32>, BONES>>;
@group(0) @binding(9) var<storage, read> ids: array<u32>;
@group(0) @binding(3) var<storage, read_write> records: array<Candidate>;

@compute @workgroup_size(128)
fn skin_bones(@builtin(workgroup_id) group: vec3<u32>,
              @builtin(local_invocation_index) lane: u32) {
    // x = point start, y = centre start, z = point count, w = pose slot.
    let job = jobs[group.x];
    let bits = masks[job.w];
    @if(RANGES) {
        let bone = group.y;
        if (bits & (1u << bone)) == 0u { return; }
        let span = spans[job.w][bone];
        for (var k = lane; k < span.y; k += 128u) {
            let i = ids[span.x + k];
            let p = points[job.x + i];
            staged[job.y + i] = skin_position(voxel_position(p), poses[job.w][bone]);
        }
    }
    @if(!RANGES) {
        for (var i = lane; i < job.z; i += 128u) {
            let p = points[job.x + i];
            let bone = voxel_bone(p);
            if (bits & (1u << bone)) != 0u {
                staged[job.y + i] = skin_position(voxel_position(p), poses[job.w][bone]);
            }
        }
    }
}

@compute @workgroup_size(128)
fn project_bones(@builtin(workgroup_id) group: vec3<u32>,
                 @builtin(local_invocation_index) lane: u32) {
    // phase addresses this view's mask. The caller clears skipped records.
    let bits = masks[draw.phase];
    let base = draw.rank_start + group.y * draw.count;
    @if(RANGES) {
        let bone = group.x;
        if (bits & (1u << bone)) == 0u { return; }
        let span = spans[draw.phase % arrayLength(&spans)][bone];
        for (var k = lane; k < span.y; k += 128u) {
            let i = ids[span.x + k];
            records[base + i] = project_candidate(i, group.y);
        }
    }
    @if(!RANGES) {
        let i = group.x * 128u + lane;
        if i >= draw.count { return; }
        let bone = voxel_bone(points[draw.point_start + i]);
        if (bits & (1u << bone)) != 0u {
            records[base + i] = project_candidate(i, group.y);
        }
    }
}
