// Fixed visibility setting from Plan 18. Plane zero is reverse-Z depth at
// four samples per pixel. The jobs address word-aligned masks after it.
// Only the separate, untimed sweep instrumentation reserves counter words.
@group(0) @binding(4) var<storage, read_write> scratch: array<atomic<u32>>;

// Skip expensive close-up layers. Even when tuning this cutoff, cap the
// edge tests at 127 px to keep signed products safe in 1/256 px units.
override VISIBILITY_CUTOFF_PX: f32;
const MAX_EDGE_PX = 127.0;
override COUNT_WORK: bool = false;
// Standard contours are generated after drawing. Only Classic's second
// billboard can contribute coverage or occlude another body here.
override LAYERS: u32 = 2u;

// Match visibility::COUNTERS. Reduce per-invocation totals before touching
// global counters. Reject overflowing measurements instead of wrapping silently.
fn count(index: u32, amount: u32) {
    let end = arrayLength(&scratch);
    let previous = atomicAdd(&scratch[end - 12u + index], amount);
    if previous + amount < previous { atomicStore(&scratch[end - 1u], 1u); }
}

// Leave uncertain points to hardware without using them to hide other points.
fn retain(job: Job, point: u32) {
    if cam.pass_id != 0u {
        let bit = 1u << (point % 32u);
        let previous = atomicOr(&scratch[job.mask_start + point / 32u], bit);
        if COUNT_WORK && (previous & bit) == 0u { count(1u, 1u); }
    }
}

@compute @workgroup_size(128)
fn visible(@builtin(global_invocation_id) id: vec3<u32>) {
    let job = jobs[id.y / LAYERS];
    let point = id.x;
    if point >= job.count { return; }
    let layer = id.y % LAYERS;
    let inset = cam.pass_id == 0u;
    if COUNT_WORK && inset && point == 0u && layer == 0u { count(0u, job.count); }
    let ch = cloud_instances[job.slot];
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
    if COUNT_WORK && inset {
        // Separate fully offscreen layers from on-screen cutoff skips.
        if any(hi_xy < vec2(0.0)) || any(lo_xy > vec2<f32>(cam.size) * 256.0) {
            count(4u, 1u);
        } else if any(hi_xy - lo_xy > vec2(limit)) {
            count(2u + layer, 1u);
        }
    }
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
    let lo = select(min(min(tl, br), min(bl, tr)) - 1,
                    vec2<i32>(max(tl.x, bl.x), max(tl.y, tr.y)) + 1, inset);
    let hi = select(max(max(tl, br), max(bl, tr)) + 1,
                    vec2<i32>(min(tr.x, br.x), min(bl.y, br.y)) - 1, inset);
    let start = max(lo >> vec2<u32>(8u), vec2<i32>(0));
    let end = min((hi + 255) >> vec2<u32>(8u), vec2<i32>(cam.size));
    if COUNT_WORK && inset {
        let span = max(end - start, vec2(0));
        count(5u + layer, u32(span.x * span.y));
    }
    var visits = 0u;
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let first = (u32(y) * cam.size.x + u32(x)) * 4u;
            for (var lane = 0u; lane < 4u; lane++) {
                if COUNT_WORK { visits += 1u; }
                let pos = vec2<i32>(x, y) * 256 + samples[lane];
                if any(pos < lo) || any(pos >= hi) { continue; }
                let lower = edge(bl, tl, pos) && edge(tl, br, pos) && edge(br, bl, pos);
                let z = bitcast<u32>(select(quad.b.z, quad.c.z, lower));
                if inset {
                    let upper = edge(tl, tr, pos) && edge(tr, br, pos) && edge(br, tl, pos);
                    if lower || upper { atomicMax(&scratch[first + lane], z); }
                } else if z + 4u >= atomicLoad(&scratch[first + lane]) {
                    // One surviving sample on any drawn layer retains the point.
                    if COUNT_WORK {
                        count(8u, visits);
                        count(9u + layer, 1u);
                    }
                    retain(job, point);
                    return;
                }
            }
        }
    }
    if COUNT_WORK { count(select(8u, 7u, inset), visits); }
}
