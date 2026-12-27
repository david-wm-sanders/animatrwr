// One reservation per deep MSAA sample. The original list and both cloud
// pages stay live until replay finishes. No fragment or colour copies.
struct DeepJobs {
    attempts: atomic<u32>,
    jobs: array<vec2u>,
}
@group(0) @binding(9) var<storage, read_write> deep_jobs: DeepJobs;
@group(0) @binding(10) var<storage, read_write> arguments: vec4u;

fn defer_replay(job: vec2u) -> bool {
    let slot = atomicAdd(&deep_jobs.attempts, 1u);
    if slot >= arrayLength(&deep_jobs.jobs) { return false; }
    deep_jobs.jobs[slot] = job;
    return true;
}

// Separate dispatch so every reservation is visible. Zero accepted jobs
// emits zero workgroups. The last word is for untimed verification only.
@compute @workgroup_size(1)
fn deep_arguments() {
    let attempts = atomicLoad(&deep_jobs.attempts);
    let count = min(attempts, arrayLength(&deep_jobs.jobs));
    arguments = vec4u((count + 63u) / 64u, 1u, 1u, attempts);
}

// Each output address is one-based. Recover the viewport pixel and MSAA
// lane from that address, then restart traversal at the original mesh head.
fn reopen(job: vec2u) -> Cursor {
    let sample = job.x - 1u;
    let pixel = sample / 4u;
    let width = textureDimensions(opaque).x;
    let p = vec3u(pixel % width, pixel / width, sample % 4u);
    return begin_sample(p, job.y);
}

@compute @workgroup_size(64)
fn deep_consume(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= min(atomicLoad(&deep_jobs.attempts), arrayLength(&deep_jobs.jobs)) { return; }
    let job = deep_jobs.jobs[id.x];
    write_sample(job.x, grouped_replay(reopen(job)));
}
