// Plan 33. A field holds the absolute screen pixel of one visible seed,
// or END. The dispatch Z selects the original MSAA lane, never a resolve.
// Each experiment owns a single main-only cloud, clipped to the viewport.
override REACH: u32 = 16u;
override BOX_DISTANCE: bool = false;
struct Window {
    origin: vec2<u32>,
    extent: vec2<u32>,
    width: u32,
    jump: u32,
}
@group(0) @binding(12) var<uniform> window: Window;
@group(0) @binding(15) var<storage, read_write> dest: array<u32>;
@group(0) @binding(16) var<storage, read> prior_field: array<u32>;

fn field_index(p: vec2<u32>, lane: u32) -> u32 {
    return (p.y * window.extent.x + p.x) * LANES + lane;
}

fn field_covered(p: vec2<u32>, lane: u32) -> bool {
    return candidate_at(vec3<u32>(p,lane), 0u, 0.).draw != END;
}

// Work in integers. A jump chain can cover at most 31 pixels per axis,
// so squared Euclidean distance fits below 4096. Use it as a secondary
// key for square distance. The lower pixel ID breaks all remaining ties.
fn rank_seed(d: vec2<u32>) -> u32 {
    let d2 = d.x*d.x + d.y*d.y;
    return select(d2, max(d.x,d.y)*4096u + d2, BOX_DISTANCE);
}
fn in_range(rank: u32) -> bool {
    return select(rank <= REACH*REACH, rank/4096u <= REACH, BOX_DISTANCE);
}

@compute @workgroup_size(16,16)
fn boundary(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= window.extent) { return; }
    let p = window.origin + id.xy;
    var seed = END;
    // An exterior destination's closest occupied sample always has an
    // exposed axial neighbour. Stepping towards the destination along
    // either nonzero axis improves at least the secondary distance.
    if field_covered(p,id.z) {
        let dx = vec2<u32>(1u,0u);
        let dy = dx.yx;
        if !field_covered(p-dx,id.z) || !field_covered(p+dx,id.z) ||
           !field_covered(p-dy,id.z) || !field_covered(p+dy,id.z) {
            seed = p.y * window.width + p.x;
        }
    }
    dest[field_index(id.xy,id.z)] = seed;
}

fn jump_seed(id: vec3<u32>) -> u32 {
    let p = window.origin + id.xy;
    var best = END;
    var cost = END;
    // Propagate through occupied samples. Crop only on the last jump.
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = id.xy + vec2<u32>(vec2<i32>(x,y)) * window.jump;
            if any(q >= window.extent) { continue; }
            let seed = prior_field[field_index(q,id.z)];
            if seed == END { continue; }
            let src = vec2<u32>(seed % window.width, seed / window.width);
            let rank = rank_seed(max(p,src) - min(p,src));
            if rank < cost || (rank == cost && seed < best) {
                best = seed;
                cost = rank;
            }
        }
    }
    return select(best, END, window.jump == 1u && !in_range(cost));
}

@compute @workgroup_size(16,16)
fn propagate(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= window.extent) { return; }
    var best = jump_seed(id);
    if window.jump == 1u && field_covered(window.origin + id.xy,id.z) { best = END; }
    dest[field_index(id.xy,id.z)] = best;
}

// Exact tiled control. Load the original surface, including interior
// samples, independently of boundary extraction. A radius of 16 needs
// (16+32)^2 words of shared storage for a single lane.
var<workgroup> pixels: array<u32,2304>;
@compute @workgroup_size(16,16)
fn exact_field(@builtin(global_invocation_id) id: vec3<u32>,
               @builtin(local_invocation_index) thread: u32,
               @builtin(workgroup_id) group: vec3<u32>) {
    let stride = 16u + 2u*REACH;
    let start = window.origin + group.xy*16u - REACH;
    for (var i = thread; i < stride*stride; i += 256u) {
        let q = start + vec2<u32>(i%stride,i/stride);
        pixels[i] = select(END,q.y*window.width+q.x,field_covered(q,id.z));
    }
    workgroupBarrier();
    if any(id.xy >= window.extent) { return; }
    let local = id.xy % 16u;
    let base = local.y*stride + local.x;
    var best = END;
    var cost = END;
    if pixels[base + REACH*(stride+1u)] == END {
        for (var y = 0u; y <= 2u*REACH; y++) {
            for (var x = 0u; x <= 2u*REACH; x++) {
                let seed = pixels[base + y*stride + x];
                if seed == END { continue; }
                let d = vec2<u32>(x,y);
                let rank = rank_seed(max(d,vec2<u32>(REACH))-min(d,vec2<u32>(REACH)));
                // Traversal is row-major, so the first equal rank wins.
                if rank < cost && in_range(rank) {
                    best = seed;
                    cost = rank;
                }
            }
        }
    }
    dest[field_index(id.xy,id.z)] = best;
}
