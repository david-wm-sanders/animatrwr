// Plan 33 Stage 4. One frozen main-only cloud. Each workgroup handles
// one MSAA lane. Stage 5 also checks the exterior beyond the cloud rectangle.
override RADIUS: i32 = 5;
override SQUARE: bool = false;
struct Filter {
    width: u32,
    near_plane: f32,
    gap: f32,
    height: u32,
}
struct Seed {
    depth: f32, // hardware reverse Z
    pixel: u32, // absolute pixel, retaining the source for later shading
}
const EMPTY_SEED = Seed(-1., END);
@group(0) @binding(12) var<uniform> filter_data: Filter;
@group(0) @binding(15) var<storage, read_write> source_pixels: array<u32>;
@group(0) @binding(16) var<storage, read_write> rows: array<Seed>;

fn inside(p: vec2<u32>) -> bool {
    let bounds = jobs[0].rect.bounds;
    return all(p >= bounds.xy) && all(p < bounds.zw);
}
fn offset(p: vec2<u32>, lane: u32) -> u32 {
    let r = jobs[0].rect.bounds;
    return ((p.y - r.y) * (r.z - r.x) + p.x - r.x) * LANES + lane;
}
fn load_seed(p: vec2<u32>, lane: u32) -> Seed {
    let hit = candidate_at(vec3<u32>(p, lane), 0u, 0.);
    if hit.draw == END { return EMPTY_SEED; }
    return Seed(hit.depth, p.y * filter_data.width + p.x);
}

// Edge detection belongs to the final destination. A horizontal source
// may lie over empty space or another surface before vertical expansion.
fn separates(dst: Seed, src: Seed) -> bool {
    if dst.pixel == END || src.depth <= dst.depth { return false; }
    return filter_data.near_plane / max(dst.depth, 1e-30)
        - filter_data.near_plane / src.depth >= filter_data.gap;
}
struct Choice {
    seed: Seed,
    d2: i32,
}
const NO_CHOICE = Choice(EMPTY_SEED, 1000);
fn expand(best: Choice, dst: Seed, src: Seed, d2: i32) -> Choice {
    if !SQUARE && d2 > RADIUS * RADIUS { return best; }
    // Row-major traversal breaks the remaining ties, as in Stage 3.
    if d2 > best.d2 || (d2 == best.d2 && src.depth <= best.seed.depth) { return best; }
    if !separates(dst, src) { return best; }
    return Choice(src, d2);
}

// 16x16 destinations plus at most five halo pixels on each side.
// RADIUS specialises the loops. Smaller radii load smaller regions.
var<workgroup> halo: array<Seed, 676>;
var<workgroup> bands: array<Seed, 416>;
fn side() -> u32 { return 16u + 2u * u32(RADIUS); }
fn fill_halo(origin: vec2<u32>, group: vec3<u32>, thread: u32) {
    let start = origin + group.xy * 16u - u32(RADIUS);
    for (var i = thread; i < side() * side(); i += 256u) {
        // Wrapped negative coordinates fail candidate_at's bounds check.
        halo[i] = load_seed(start + vec2<u32>(i % side(), i / side()), group.z);
    }
    workgroupBarrier();
}

fn search(p: vec2<u32>, lane: u32, local: vec2<u32>, tiled: bool) {
    if !inside(p) { return; }
    var dst = EMPTY_SEED;
    if tiled {
        dst = halo[(local.y + u32(RADIUS)) * side() + local.x + u32(RADIUS)];
    } else {
        dst = load_seed(p, lane);
    }
    var best = NO_CHOICE;
    if dst.pixel != END {
        for (var y = -RADIUS; y <= RADIUS; y++) {
            for (var x = -RADIUS; x <= RADIUS; x++) {
                let d2 = x*x + y*y;
                if d2 == 0 || d2 > best.d2 || (!SQUARE && d2 > RADIUS*RADIUS) { continue; }
                var src = EMPTY_SEED;
                if tiled {
                    src = halo[(local.y + u32(y+RADIUS))*side() + local.x + u32(x+RADIUS)];
                } else {
                    src = load_seed(p + vec2<u32>(vec2<i32>(x,y)), lane);
                }
                best = expand(best, dst, src, d2);
            }
        }
    }
    source_pixels[offset(p,lane)] = best.seed.pixel;
}

@compute @workgroup_size(16,16)
fn exhaustive(@builtin(global_invocation_id) id: vec3<u32>) {
    search(id.xy + jobs[0].rect.bounds.xy, id.z, id.xy % 16u, false);
}

@compute @workgroup_size(16,16)
fn tiled_search(@builtin(global_invocation_id) id: vec3<u32>,
                @builtin(workgroup_id) group: vec3<u32>,
                @builtin(local_invocation_index) thread: u32) {
    fill_halo(jobs[0].rect.bounds.xy, group, thread);
    search(id.xy + jobs[0].rect.bounds.xy, id.z, id.xy % 16u, true);
}

// Keep the frontmost source in each row, breaking ties by horizontal
// distance and then leftmost. This preserves existence for a square.
// A disk can lose an eligible source behind a discarded corner.
fn row_choice(best: Choice, src: Seed, dx: i32) -> Choice {
    if src.depth > best.seed.depth || (src.depth == best.seed.depth && dx*dx < best.d2) {
        return Choice(src, dx*dx);
    }
    return best;
}
@compute @workgroup_size(16,16)
fn horizontal(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = id.xy + jobs[0].rect.bounds.xy;
    if !inside(p) { return; }
    var best = NO_CHOICE;
    for (var x = -RADIUS; x <= RADIUS; x++) {
        best = row_choice(best, load_seed(p + vec2<u32>(u32(x),0u), id.z), x);
    }
    rows[offset(p,id.z)] = best.seed;
}

fn from_row(best: Choice, dst: Seed, src: Seed, col: u32, dy: i32) -> Choice {
    if src.pixel == END { return best; }
    let dx = i32(src.pixel % filter_data.width) - i32(col);
    return expand(best, dst, src, dx*dx + dy*dy);
}
@compute @workgroup_size(16,16)
fn vertical(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = id.xy + jobs[0].rect.bounds.xy;
    if !inside(p) { return; }
    let dst = load_seed(p, id.z);
    var best = NO_CHOICE;
    if dst.pixel != END {
        for (var y = -RADIUS; y <= RADIUS; y++) {
            let q = p + vec2<u32>(0u,u32(y));
            if inside(q) {
                best = from_row(best, dst, rows[offset(q,id.z)], p.x, y);
            }
        }
    }
    source_pixels[offset(p,id.z)] = best.seed.pixel;
}

@compute @workgroup_size(16,16)
fn fused(@builtin(global_invocation_id) id: vec3<u32>,
         @builtin(workgroup_id) group: vec3<u32>,
         @builtin(local_invocation_index) thread: u32) {
    fill_halo(jobs[0].rect.bounds.xy, group, thread);
    for (var i = thread; i < 16u * side(); i += 256u) {
        let start = (i / 16u) * side() + i % 16u;
        var row = NO_CHOICE;
        for (var x = -RADIUS; x <= RADIUS; x++) {
            row = row_choice(row, halo[start + u32(x+RADIUS)], x);
        }
        bands[i] = row.seed;
    }
    // Even invocations outside the partial right/bottom tile contributed.
    workgroupBarrier();
    let p = id.xy + jobs[0].rect.bounds.xy;
    if !inside(p) { return; }
    let local = id.xy % 16u;
    let dst = halo[(local.y + u32(RADIUS))*side() + local.x + u32(RADIUS)];
    var best = NO_CHOICE;
    if dst.pixel != END {
        for (var y = -RADIUS; y <= RADIUS; y++) {
            let src = bands[thread + u32(y+RADIUS)*16u];
            best = from_row(best, dst, src, p.x, y);
        }
    }
    source_pixels[offset(p,id.z)] = best.seed.pixel;
}

// Stage 5 sharpness diagnostic. A mask comparison only, so no source
// tie-break is needed. Distances come from the same unexpanded winners.
// The exterior includes destinations beyond the projected cloud rectangle.
@compute @workgroup_size(16,16)
fn edge_masks(@builtin(global_invocation_id) id: vec3<u32>,
              @builtin(workgroup_id) group: vec3<u32>,
              @builtin(local_invocation_index) thread: u32) {
    fill_halo(vec2<u32>(0u), group, thread);
    if id.x >= filter_data.width || id.y >= filter_data.height { return; }
    let local = id.xy % 16u + u32(RADIUS);
    let dst = halo[local.y*side() + local.x];
    let covered = dst.pixel != END;
    let reach = select(4, 2, covered);
    var disk2 = 255;
    var square = 255;
    for (var y = -reach; y <= reach; y++) {
        for (var x = -reach; x <= reach; x++) {
            let q = vec2<u32>(vec2<i32>(local) + vec2<i32>(x,y));
            let src = halo[q.y*side()+q.x];
            if src.pixel == END || (covered && !separates(dst,src)) { continue; }
            // The Euclidean and Chebyshev minima can come from different seeds.
            disk2 = min(disk2, x*x+y*y);
            square = min(square, max(abs(x),abs(y)));
        }
    }
    // Keep corner-only destinations. A disk can miss even when the
    // nearest square reaches this lane at the largest tested radius.
    let index = (id.y * filter_data.width + id.x) * LANES + id.z;
    source_pixels[index] = u32(disk2) | (u32(square) << 8u) | select(0u,65536u,covered);
}
