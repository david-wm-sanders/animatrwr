// Plan 33. Each lane carries up to K distinct owners. The upper byte of
// a seed is the style ID, the lower 24 bits are the window pixel index.
// These are diagnostic limits. Do not use a fixed K for transparency.
override K: u32 = 1u;
override WEIGHTED: bool = false;
const EMPTY = 0xffffffffu;
struct Params {
    size: vec2<u32>,
    step_px: u32, // zero initialises from a mask of exposed source owners
    pulse: u32,
}
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;

fn address(p: vec2<u32>, lane: u32) -> u32 {
    return (p.y*params.size.x + p.x)*4u + lane;
}

fn width(owner: u32) -> u32 {
    return array<u32,5>(params.pulse,2u,5u,3u,4u)[owner];
}

fn score(seed: u32, p: vec2<u32>) -> f32 {
    let i = seed & 0xffffffu;
    let q = vec2<u32>(i%params.size.x, i/params.size.x);
    let d = vec2<f32>(max(p,q)-min(p,q));
    let d2 = dot(d,d);
    if WEIGHTED {
        // Only red pulses. Keep these physical widths in sync with review.
        return sqrt(d2) - f32(width(seed >> 24u));
    }
    return d2;
}

@compute @workgroup_size(16,16)
fn propagate_owners(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= params.size) { return; }
    propagate(id,K);
}

fn propagate(id: vec3<u32>, stride: u32) {
    let index = address(id.xy,id.z);
    var seeds = vec4<u32>(EMPTY);
    var scores = vec4<f32>(1e9);
    if params.step_px == 0u {
        // All seeds at the same pixel have zero distance. Extract red
        // first for geometric ties. Weighted mode chooses the widest.
        var mask = src[index];
        for (var i=0u; i<K && mask!=0u; i++) {
            var owner = firstTrailingBit(mask);
            if WEIGHTED {
                var left = mask;
                while left!=0u {
                    let o = firstTrailingBit(left);
                    if width(o) > width(owner) { owner = o; }
                    left &= left-1u;
                }
            }
            seeds[i] = (owner<<24u) | (index/4u);
            mask &= ~(1u<<owner);
        }
    } else {
        for (var y=-1; y<=1; y++) {
            for (var x=-1; x<=1; x++) {
                let q = id.xy + vec2<u32>(vec2<i32>(x,y))*params.step_px;
                if any(q >= params.size) { continue; }
                let base = address(q,id.z)*stride;
                for (var j=0u; j<K; j++) {
                    let seed = src[base+j];
                    if seed==EMPTY { break; }
                    let cost = score(seed,id.xy);
                    // Update the same owner in place, otherwise challenge
                    // the worst slot. Empty slots sort after every seed.
                    var slot = 0u;
                    for (var i=0u; i<K; i++) {
                        if (seeds[i]>>24u)==(seed>>24u) { slot=i; break; }
                        if scores[i]>scores[slot] ||
                            (scores[i]==scores[slot] && seeds[i]>seeds[slot]) { slot=i; }
                    }
                    if cost<scores[slot] || (cost==scores[slot] && seed<seeds[slot]) {
                        seeds[slot]=seed;
                        scores[slot]=cost;
                    }
                }
            }
        }
    }
    for (var i=0u; i<stride; i++) {
        dst[index*stride+i] = seeds[i];
    }
}

// One 8x8 workgroup per listed tile and sample lane. All neighbours
// share a two-word stride, even for the K=1 specialisation.
@group(0) @binding(3) var<storage, read> lists: array<u32>;

@compute @workgroup_size(8,8)
fn propagate_tiles(@builtin(workgroup_id) group: vec3<u32>,
                   @builtin(local_invocation_id) local: vec3<u32>) {
    let tiles = (params.size + 7u) / 8u;
    let index = lists[(K - 1u) * tiles.x * tiles.y + group.x];
    let p = vec2<u32>(index % tiles.x, index / tiles.x) * 8u + local.xy;
    if any(p >= params.size) { return; }
    propagate(vec3<u32>(p, group.z), 2u);
}
