import bevy_animated_pointclouds::shaders::formats::voxel8::{VoxelPoint8, voxel_position, voxel_bone};
import bevy_animated_pointclouds::shaders::animation::skinning::skin_position;

// Group each dispatch by point page and pose buffer. Each workgroup
// processes one character independently of its cameras and both layers.
// A dispatch binds one page. The slot remains local to that page.
@if(!MATRIX32)
const MAX_BONES: u32 = 17u;
@if(MATRIX32)
const MAX_BONES: u32 = 32u;
// Both slots are single words, but address different tables.
struct PoseSlot { value: u32, }
@if(MASKED_SKINNING)
struct CloudInstanceSlot { value: u32, }

struct Job {
    point_start: u32,
    centre_start: u32,
    count: u32,
    pose_slot: PoseSlot,
    @if(MASKED_SKINNING)
    slot: CloudInstanceSlot,
}

@group(0) @binding(0) var<storage, read> points: array<VoxelPoint8>;
@group(0) @binding(1) var<storage, read> poses: array<array<mat4x4<f32>, MAX_BONES>>;
@group(0) @binding(2) var<storage, read> jobs: array<Job>;
@group(0) @binding(3) var<storage, read_write> centres: array<vec4<f32>>;
@if(MASKED_SKINNING)
@group(0) @binding(4) var<storage, read> visible: array<u32>;

@if(MASKED_SKINNING)
fn is_visible(slot: CloudInstanceSlot) -> bool {
    return (visible[slot.value >> 5u] & (1u << (slot.value & 31u))) != 0u;
}

@compute @workgroup_size(128)
fn skin_centres(@builtin(workgroup_id) group: vec3<u32>,
                @if(VIEW_BATCH) @builtin(num_workgroups) grid: vec3<u32>,
                @builtin(local_invocation_index) lane: u32) {
    @if(VIEW_BATCH) let index = group.y * grid.x + group.x;
    @if(!VIEW_BATCH) let index = group.x;
    @if(VIEW_BATCH) if index >= arrayLength(&jobs) { return; }
    let job = jobs[index];
    @if(MASKED_SKINNING)
    if !is_visible(job.slot) {
        return;
    }
    for (var i = lane; i < job.count; i += 128u) {
        // Read just the position word. Skinning never needs the colour channel.
        let point = VoxelPoint8(points[job.point_start + i].position_and_bone, 0u);
        let bone = poses[job.pose_slot.value][voxel_bone(point)];
        centres[job.centre_start + i] = skin_position(voxel_position(point), bone);
    }
}
