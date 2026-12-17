// Group each dispatch by point page and pose buffer. Each workgroup
// processes one character independently of its cameras and both layers.
const MAX_BONES: u32 = 17u;
struct Job {
    point_start: u32,
    centre_start: u32,
    count: u32,
    pose_slot: u32,
}

@group(0) @binding(0) var<storage, read> points: array<vec2<u32>>;
@group(0) @binding(1) var<storage, read> poses: array<array<mat4x4<f32>, MAX_BONES>>;
@group(0) @binding(2) var<storage, read> jobs: array<Job>;
@group(0) @binding(3) var<storage, read_write> centres: array<vec4<f32>>;

@compute @workgroup_size(128)
fn skin_centres(@builtin(workgroup_id) group: vec3<u32>,
                @builtin(local_invocation_index) lane: u32) {
    let job = jobs[group.x];
    for (var i = lane; i < job.count; i += 128u) {
        let word = points[job.point_start + i].x;
        let xyz = vec3<u32>(word, word >> 9u, word >> 18u) & vec3<u32>(511u);
        let position = vec3<f32>(xyz) - vec3<f32>(256.0);
        let bone = poses[job.pose_slot][word >> 27u];
        centres[job.centre_start + i] = bone * vec4<f32>(position, 1.0);
    }
}
