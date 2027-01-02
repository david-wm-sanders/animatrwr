// Stage 7D. Each view owns a current-frame opaque depth page. Four
// reverse-Z samples per pixel. Zero is an uncovered sample and prevents
// that cell from proving occlusion. Transparent clouds never write here.
import bevy_animated_pointclouds::shaders::raster::footprint::Candidate;
import bevy_animated_pointclouds::shaders::raster::footprint::locations;

struct Info {
    size: vec2<u32>,
    stride: u32,
    row: u32,
}
struct Query {
    lo: vec2<u32>,
    hi: vec2<u32>, // exclusive pixel coordinates, rounded outwards
    nearest: u32,
    slot: u32,
}
@group(0) @binding(0) var<storage, read> info: Info;
@group(0) @binding(1) var<storage, read> opaque: array<vec4<u32>>;
@group(0) @binding(2) var<storage, read_write> fine: array<u32>;
@group(0) @binding(3) var<storage, read_write> coarse: array<u32>;
@group(0) @binding(4) var<storage, read> tests: array<Query>;
@group(0) @binding(5) var<storage, read_write> masks: array<atomic<u32>>;

var<workgroup> minima: array<u32, 64>;

@compute @workgroup_size(8,8)
fn reduce8(@builtin(global_invocation_id) p: vec3<u32>,
           @builtin(local_invocation_index) i: u32,
           @builtin(workgroup_id) tile: vec3<u32>) {
    // Ignore padding outside the viewport, but never an in-view hole.
    var z = 0xffffffffu;
    if all(p.xy < info.size) {
        let s = opaque[p.y * info.size.x + p.x];
        z = min(min(s.x,s.y),min(s.z,s.w));
    }
    minima[i] = z;
    for (var step = 32u; step > 0u; step >>= 1u) {
        workgroupBarrier();
        if i < step { minima[i] = min(minima[i],minima[i + step]); }
    }
    if i == 0u { fine[tile.y * ((info.size.x + 7u) / 8u) + tile.x] = minima[0]; }
}

@compute @workgroup_size(8,8)
fn reduce32(@builtin(global_invocation_id) p: vec3<u32>) {
    let extent = (info.size + vec2<u32>(7u)) / 8u;
    let lo = p.xy * 4u;
    if any(lo >= extent) { return; }
    let hi = min(lo + vec2<u32>(4u), extent);
    var z = 0xffffffffu;
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            z = min(z, fine[y * extent.x + x]);
        }
    }
    coarse[p.y * ((extent.x + 3u) / 4u) + p.x] = z;
}

fn hidden(q: Query) -> bool {
    if any(q.hi <= q.lo) { return false; }
    // Test every intersected cell. A coarse cell that cannot prove a
    // large box hidden keeps the draw for the exact sample test.
    var wide = false;
    @if(HIERARCHY) { wide = any(q.hi - q.lo > vec2<u32>(64u)); }
    let side = select(8u,32u,wide);
    let columns = (info.size.x + side - 1u) / side;
    let lo = q.lo / side;
    let hi = (q.hi + vec2<u32>(side - 1u)) / side;
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            let i = y * columns + x;
            @if(HIERARCHY) {
                if wide {
                    if q.nearest >= coarse[i] { return false; }
                    continue;
                }
            }
            if q.nearest >= fine[i] { return false; }
        }
    }
    return true;
}

@compute @workgroup_size(64)
fn select_draws(@builtin(global_invocation_id) p: vec3<u32>) {
    if p.x >= arrayLength(&tests) { return; }
    let q = tests[p.x];
    if q.slot == 0xffffffffu || hidden(q) { return; }
    let index = q.slot / 32u;
    let bit = 1u << (q.slot % 32u);
    atomicOr(&masks[index],bit);
    atomicOr(&masks[info.row * info.stride + index],bit);
}

// A common per-rank coverage sink makes the final sample test observable.
// This probe stops before winner selection and colour composition.
@group(0) @binding(6) var<storage, read> records: array<Candidate>;
@group(0) @binding(7) var<storage, read_write> counts: array<u32>;
@compute @workgroup_size(128)
fn covered(@builtin(global_invocation_id) p: vec3<u32>) {
    if p.x >= arrayLength(&records) { return; }
    let b = records[p.x];
    var hits = 0u;
    let stop = (b.hi + vec2<u32>(255u)) / 256u;
    for (var y = b.lo.y / 256u; y < stop.y; y++) {
        for (var x = b.lo.x / 256u; x < stop.x; x++) {
            var z = vec4<u32>(0u);
            @if(DEPTH) { z = opaque[y * info.size.x + x]; }
            for (var i = 0u; i < 4u; i++) {
                let xy = vec2<u32>(x,y) * 256u + locations[i];
                if b.depth < z[i] { continue; }
                if all(xy >= b.lo) && all(xy < b.hi) { hits++; }
            }
        }
    }
    counts[p.x] = hits;
}
