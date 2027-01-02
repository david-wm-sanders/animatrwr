// Independent compute producer for the small, axis-aligned 4x fixtures.
// projection.wgsl supplies the camera, posed-point projection and MSAA grid.
// Jobs can arrive in any order. Their tile bases identify the original draw.
struct Job {
    bounds: vec4u,
    tile_base: u32,
    slot: u32,
    start: u32,
    count: u32,
}
struct Hit {
    depth: f32,
    owner: u32,
}
@group(0) @binding(4) var<storage, read_write> slots: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read_write> winners: array<Hit>;
var<workgroup> occupied: atomic<u32>;
var<workgroup> reservation: u32;

// One thread tests one sample against every point of one arm. This avoids
// global depth races and deliberately trades throughput for simplicity.
// Both cameras look along Z, so depth is constant across a billboard.
fn closest(job: Job, pixel: vec2u, lane: u32) -> Hit {
    let pos = vec2i(pixel) * 256 + samples[lane];
    let ch = cloud_instances[job.slot];
    var hit = Hit(-1., 0u);
    // Match GreaterEqual and the hardware main-then-outline draw order.
    for (var layer = 0u; layer < 2u; layer++) {
        for (var i = 0u; i < job.count; i++) {
            let center = centres[job.start + i] * ch.world_from_local;
            let quad = corners(center, ch, layer);
            if any(pos < vec2i(quad.a.xy)) || any(pos >= vec2i(quad.b.xy)) { continue; }
            if quad.a.z >= hit.depth {
                hit = Hit(quad.a.z, 1u + 2u * i + layer);
            }
        }
    }
    return hit;
}

@compute @workgroup_size(8, 8, 4)
fn raster_cloud(@builtin(workgroup_id) group: vec3u,
                @builtin(local_invocation_id) local: vec3u) {
    let job = jobs[group.z];
    let tile = job.bounds.xy / 8u + group.xy;
    // All lanes agree on this test, including padding for the shorter job.
    if any(tile * 8u >= job.bounds.zw) { return; }
    let pixel = tile * 8u + local.xy;
    var hit = Hit(-1., 0u);
    if all(pixel >= job.bounds.xy) && all(pixel < job.bounds.zw) {
        hit = closest(job, pixel, local.z);
        if hit.owner != 0u { atomicStore(&occupied, 1u); }
    }
    workgroupBarrier();
    if all(local == vec3u(0u)) {
        reservation = 0xffffffffu;
        if atomicLoad(&occupied) != 0u {
            let slot = atomicAdd(&slots[0], 1u);
            if slot < arrayLength(&winners) / 256u { reservation = slot; }
        }
        let columns = (job.bounds.z - 1u) / 8u - job.bounds.x / 8u + 1u;
        atomicStore(&slots[job.tile_base + group.y * columns + group.x], reservation);
    }
    workgroupBarrier();
    if reservation != 0xffffffffu {
        let index = ((reservation * 8u + local.y) * 8u + local.x) * 4u + local.z;
        winners[index] = hit;
    }
}
