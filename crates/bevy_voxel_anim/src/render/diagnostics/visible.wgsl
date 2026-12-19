// Fixed visibility setting from Plan 18. Plane zero is reverse-Z depth at
// four samples per pixel. The jobs address word-aligned masks after it.
// No ownership IDs, diagnostic counters or reference images are needed.
@group(0) @binding(4) var<storage, read_write> scratch: array<atomic<u32>>;

// Skip expensive close-up layers. Even when tuning this cutoff, cap the
// edge tests at 127 px to keep signed products safe in 1/256 px units.
override VISIBILITY_CUTOFF_PX: f32;
const MAX_EDGE_PX = 127.0;

// Leave uncertain points to hardware without using them to hide other points.
fn retain(job: Job, point: u32) {
    if cam.pass_id != 0u {
        atomicOr(&scratch[job.mask_start + point / 32u], 1u << (point % 32u));
    }
}

@compute @workgroup_size(128)
fn visible(@builtin(global_invocation_id) id: vec3<u32>) {
    let job = jobs[id.y >> 1u];
    let point = id.x;
    if point >= job.count { return; }
    let layer = id.y & 1u;
    let ch = characters[job.slot];
    let center = centres[job.centre_start + point] * ch.world_from_local;
    let clip = project(center);
    if clip.w <= clip.z + 0.001 || clip.z < 0.0 {
        retain(job, point);
        return;
    }

    let quad = corners(center, ch, layer);
    // Retain oversized layers without letting them occlude other points.
    let lo_xy = min(min(quad.a.xy, quad.b.xy), min(quad.c.xy, quad.d.xy));
    let hi_xy = max(max(quad.a.xy, quad.b.xy), max(quad.c.xy, quad.d.xy));
    let limit = min(VISIBILITY_CUTOFF_PX, MAX_EDGE_PX) * 256.0;
    if any(hi_xy - lo_xy > vec2(limit)) ||
        any(max(abs(lo_xy), abs(hi_xy)) > vec2(1e9)) ||
        max(max(quad.a.z, quad.b.z), max(quad.c.z, quad.d.z)) >= 1.0 {
        retain(job, point);
        return;
    }
    let tl = vec2<i32>(quad.a.xy);
    let br = vec2<i32>(quad.b.xy);
    let bl = vec2<i32>(quad.c.xy);
    let tr = vec2<i32>(quad.d.xy);
    // Only the inset region can occlude. The second pass searches the
    // expanded footprint so a shared edge cannot remove a contributor.
    let inset = cam.pass_id == 0u;
    let lo = select(min(min(tl, br), min(bl, tr)) - 1,
                    vec2<i32>(max(tl.x, bl.x), max(tl.y, tr.y)) + 1, inset);
    let hi = select(max(max(tl, br), max(bl, tr)) + 1,
                    vec2<i32>(min(tr.x, br.x), min(bl.y, br.y)) - 1, inset);
    let start = max(lo >> vec2<u32>(8u), vec2<i32>(0));
    let end = min((hi + 255) >> vec2<u32>(8u), vec2<i32>(cam.size));
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let first = (u32(y) * cam.size.x + u32(x)) * 4u;
            for (var lane = 0u; lane < 4u; lane++) {
                let pos = vec2<i32>(x, y) * 256 + samples[lane];
                if any(pos < lo) || any(pos >= hi) { continue; }
                let lower = edge(bl, tl, pos) && edge(tl, br, pos) && edge(br, bl, pos);
                let z = bitcast<u32>(select(quad.b.z, quad.c.z, lower));
                if inset {
                    let upper = edge(tl, tr, pos) && edge(tr, br, pos) && edge(br, tl, pos);
                    if lower || upper { atomicMax(&scratch[first + lane], z); }
                } else if z + 4u >= atomicLoad(&scratch[first + lane]) {
                    // One surviving sample on either layer retains the point.
                    retain(job, point);
                    return;
                }
            }
        }
    }
}
