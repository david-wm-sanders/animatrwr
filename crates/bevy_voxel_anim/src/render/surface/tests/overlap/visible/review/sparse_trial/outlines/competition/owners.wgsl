// Plan 33. Each lane carries up to K distinct owners for optional effects.
// Absolute: [owner:8 | window pixel:24]. Relative: [owner:20 | dy:6 | dx:6].
// Bias both offsets by 31. Values 0..62 preserve raster tie order at the
// destination even across zero. 63 is unused, so EMPTY cannot be a seed.
override RELATIVE: bool = false;
const ZERO_OFFSET = 31u * 64u + 31u;
override EXPLICIT_PAIR: bool = false;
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

fn owner_of(seed: u32) -> u32 {
    return seed >> select(24u,12u,RELATIVE);
}

fn squared_distance(seed: u32, p: vec2<u32>) -> f32 {
    if RELATIVE {
        let d = vec2<f32>(f32(seed & 63u),f32((seed >> 6u) & 63u)) - 31.0;
        return dot(d,d);
    }
    let i = seed & 0xffffffu;
    let q = vec2<u32>(i%params.size.x, i/params.size.x);
    let d = vec2<f32>(max(p,q)-min(p,q));
    return dot(d,d);
}

fn score(seed: u32, p: vec2<u32>) -> f32 {
    let d2 = squared_distance(seed,p);
    if WEIGHTED {
        // Only red pulses. Keep these physical widths in sync with review.
        return sqrt(d2) - f32(width(owner_of(seed)));
    }
    return d2;
}

// Moving from the neighbour to the destination adds the jump to both
// biased offsets. Their entire range stays in 0..62, without field carry.
fn rebase(word: u32, x: i32, y: i32, jump: u32) -> u32 {
    return word + bitcast<u32>(64*y + x)*jump;
}

// Keep candidate replacement and tie order identical across memory paths.
fn offer(seeds: ptr<function, vec4<u32>>, scores: ptr<function, vec4<f32>>,
         seed: u32, cost: f32) {
    // Update the same owner in place, otherwise challenge
    // the worst slot. Empty slots sort after every seed.
    var slot = 0u;
    for (var i=0u; i<K; i++) {
        if owner_of((*seeds)[i])==owner_of(seed) { slot=i; break; }
        if (*scores)[i]>(*scores)[slot] ||
            ((*scores)[i]==(*scores)[slot] && (*seeds)[i]>(*seeds)[slot]) { slot=i; }
    }
    if cost<(*scores)[slot] || (cost==(*scores)[slot] && seed<(*seeds)[slot]) {
        (*seeds)[slot]=seed;
        (*scores)[slot]=cost;
    }
}

// Stage 9E. Keep two scalar candidates in their original slots. Sorting
// them would change the traversal order seen by the next jump.
struct Candidate {
    seed: u32,
    cost: f32,
}

fn better(a: Candidate, b: Candidate) -> bool {
    return a.cost < b.cost || (a.cost == b.cost && a.seed < b.seed);
}

fn offer_pair(a: ptr<function, Candidate>, b: ptr<function, Candidate>, seed: u32) {
    // Relative geometric seeds carry the distance in their offsets.
    let next = Candidate(seed, squared_distance(seed, vec2<u32>(0u)));
    let owner = owner_of(seed);
    // Replace a duplicate only in its own slot. A new owner challenges
    // the worse slot, choosing A first when both slots are empty.
    if owner != owner_of((*a).seed) &&
       (owner == owner_of((*b).seed) || better(*a, *b)) {
        if better(next, *b) { *b = next; }
    } else if better(next, *a) {
        *a = next;
    }
}

fn jump_pair(id: vec3<u32>, index: u32) {
    var a = Candidate(EMPTY, 1e9);
    var b = Candidate(EMPTY, 1e9);
    for (var y=-1; y<=1; y++) {
        for (var x=-1; x<=1; x++) {
            let q = id.xy + vec2<u32>(vec2<i32>(x,y))*params.step_px;
            if any(q >= params.size) { continue; }
            let base = address(q,id.z)*2u;
            let first = src[base];
            if first == EMPTY { continue; }
            offer_pair(&a,&b,rebase(first,x,y,params.step_px));
            let second = src[base+1u];
            if second != EMPTY {
                offer_pair(&a,&b,rebase(second,x,y,params.step_px));
            }
        }
    }
    dst[index*2u] = a.seed;
    dst[index*2u+1u] = b.seed;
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
            seeds[i] = select((owner<<24u) | (index/4u),
                              (owner<<12u) | ZERO_OFFSET, RELATIVE);
            mask &= ~(1u<<owner);
        }
    } else if EXPLICIT_PAIR {
        jump_pair(id,index);
        return;
    } else {
        for (var y=-1; y<=1; y++) {
            for (var x=-1; x<=1; x++) {
                let q = id.xy + vec2<u32>(vec2<i32>(x,y))*params.step_px;
                if any(q >= params.size) { continue; }
                let base = address(q,id.z)*stride;
                for (var j=0u; j<K; j++) {
                    var seed = src[base+j];
                    if seed==EMPTY { break; }
                    if RELATIVE { seed = rebase(seed,x,y,params.step_px); }
                    offer(&seeds,&scores,seed,score(seed,id.xy));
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
