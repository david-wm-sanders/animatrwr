// Each tile owns 16 x 16 x 4 heads. Reuse the same pool only after the
// compute pass has written all its samples. The failure word spans tiles.
struct Triangle {
    clip: array<vec4f, 3>,
    colour: vec4f,
    cull: vec4f,
}
struct Node {
    rgba: vec4f,
    depth: f32,
    key: u32,
    next: u32,
    pad: u32,
}
// The CPU copies the initial spill index followed by the active origins.
// A single failure word survives all batches in this view.
struct TileBatch {
    failed: atomic<u32>,
    spill: atomic<u32>,
    origins: array<vec2u, ORIGIN_SLOTS>,
    heads: array<atomic<u32>>,
}

@group(0) @binding(0) var<storage, read> triangles: array<Triangle>;
@group(0) @binding(1) var opaque: texture_depth_multisampled_2d;
@group(0) @binding(2) var<storage, read_write> tile: TileBatch;
@group(0) @binding(3) var<storage, read_write> pool: array<Node>;
@group(0) @binding(4) var<storage, read_write> output: array<vec2u>;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) index: u32,
    @location(1) @interpolate(perspective, sample) zw: vec2f,
    @location(2) @interpolate(flat) slot: u32,
}
@vertex
fn vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Vertex {
    let clip = triangles[i].clip[v % 3u];
    return Vertex(clip, i, clip.zw, v / 3u);
}

@fragment
fn capture(input: Vertex, @builtin(front_facing) front: bool, @builtin(sample_index) lane: u32) {
    let pixel = vec2u(input.position.xy);
    // A scissor spans one horizontal run. Slots are consecutive within
    // the batch. Recover the owning tile and its local pixel without
    // another storage lookup. A singleton always has offset.x < 16.
    let offset = pixel - tile.origins[input.slot];
    let owner = input.slot + offset.x / 16u;
    let head = owner * 1024u + (offset.y * 16u + offset.x % 16u) * 4u + lane;

    store_sample(input, front, lane, head);
}

// Tile draws and rectangular capture share the depth test, stable triangle
// key and overflow handling. Only the mapping to a sample head differs.
fn store_sample(input: Vertex, front: bool, lane: u32, head: u32) {
    let t = triangles[input.index];
    if (front && t.cull.x > 0.) || (!front && t.cull.x < 0.) { discard; }
    let pixel = vec2u(input.position.xy);
    let depth = input.zw.x / input.zw.y;
    if t.colour.a <= 0. || depth < textureLoad(opaque, vec2i(pixel), i32(lane)) { discard; }

    // Claim the primary slot if the list is empty. Two racing invocations
    // must not both write to it. A weak exchange may fail spuriously.
    var link = atomicCompareExchangeWeak(&tile.heads[head], 0u, head + 1u);
    while !link.exchanged && link.old_value == 0u {
        link = atomicCompareExchangeWeak(&tile.heads[head], 0u, head + 1u);
    }
    var slot = head;
    var next = 0u;
    if !link.exchanged {
        slot = atomicAdd(&tile.spill, 1u);
        if slot >= arrayLength(&pool) {
            atomicStore(&tile.failed, 1u);
            return;
        }
        next = atomicExchange(&tile.heads[head], slot + 1u);
    }
    let c = t.colour;
    pool[slot] = Node(vec4f(c.rgb * c.a, c.a), depth, input.index, next, 0u);
}

// Each specialisation supplies Cursor, begin_sample, next_key and colour.
// Negative depth ends a stream. Zero is valid at the far plane. Draw keys
// are unique per sample, so the deep path can resume after an exact tie.
struct Key {
    depth: f32,
    draw: u32,
    address: u32,
}
const NO_KEY = Key(-1., 0u, 0u);

fn mesh_key(link: u32, base: u32) -> Key {
    let n = pool[link - 1u];
    return Key(n.depth, base + n.key, link - 1u);
}

// Reverse Z. The sorting network and exact replay use the same tie rule.
fn before(a: Key, b: Key) -> bool {
    return a.depth < b.depth || (a.depth == b.depth && a.draw < b.draw);
}

fn over(front: vec4f, back: vec4f) -> vec4f {
    return front + (1. - front.a) * back;
}

// Rare deep samples use repeated selection with constant private storage.
// Never drop the ninth layer or rely on the order of atomic exchanges.
fn deep(start: Cursor) -> vec4f {
    var result = vec4f(0.);
    var last = NO_KEY;
    loop {
        var pick = NO_KEY;
        var cursor = start;
        loop {
            let key = next_key(&cursor);
            if key.depth < 0. { break; }
            if before(last, key) && (pick.depth < 0. || before(key, pick)) {
                pick = key;
            }
        }
        if pick.depth < 0. { break; }
        result = over(colour(pick), result);
        last = pick;
    }
    return result;
}

// Experimental replay for a ninth key. Reverse the complete (depth, rank)
// order, including ties. Never discard a faint layer using a threshold.
fn nearest_first(start: Cursor) -> vec4f {
    var rgb = vec3f(0.);
    var transmission = 1.;
    var last = NO_KEY;
    loop {
        var pick = NO_KEY;
        var cursor = start;
        loop {
            let key = next_key(&cursor);
            if key.depth < 0. { break; }
            if (last.depth < 0. || before(key, last)) && before(pick, key) {
                pick = key;
            }
        }
        if pick.depth < 0. { break; }
        let c = colour(pick);
        rgb += transmission * c.rgb;
        transmission *= 1. - c.a;
        if transmission == 0. { break; }
        last = pick;
    }
    return vec4f(rgb, 1. - transmission);
}

// Eight named keys use the trial's odd-even sorting network. Only fetch
// colours once the final order is known.
fn compare_keys(a: ptr<function, Key>, b: ptr<function, Key>) {
    if before(*b, *a) {
        let tmp = *a;
        *a = *b;
        *b = tmp;
    }
}

// Collect the next four or eight keys in one traversal. An insertion
// carries the larger key onward and discards only the largest at the end.
// Use named slots so the pipeline can eliminate the unused upper four.
fn grouped_replay(start: Cursor) -> vec4f {
    var result = vec4f(0.);
    var last = NO_KEY;
    // Valid reverse-Z depths are in [0, 1]. Never fetch an empty slot.
    let empty = Key(2., 0u, 0u);
    loop {
        var a = empty; var b = empty; var c = empty; var d = empty;
        var e = empty; var f = empty; var g = empty; var h = empty;
        var cursor = start;
        var eligible = 0u;
        loop {
            var key = next_key(&cursor);
            if key.depth < 0. { break; }
            if !before(last, key) { continue; }
            eligible++;
            compare_keys(&a, &key);
            compare_keys(&b, &key);
            compare_keys(&c, &key);
            compare_keys(&d, &key);
            if REPLAY_WIDTH == 8u {
                compare_keys(&e, &key);
                compare_keys(&f, &key);
                compare_keys(&g, &key);
                compare_keys(&h, &key);
            }
        }
        // We know the exact remaining count, even for a full final group.
        // Advance past the complete (depth, draw) pair to split ties safely.
        if eligible == 0u { break; }
        result = over(colour(a), result);
        if eligible >= 2u { result = over(colour(b), result); }
        if eligible >= 3u { result = over(colour(c), result); }
        if eligible >= 4u { result = over(colour(d), result); }
        last = d;
        if REPLAY_WIDTH == 8u {
            if eligible >= 5u { result = over(colour(e), result); }
            if eligible >= 6u { result = over(colour(f), result); }
            if eligible >= 7u { result = over(colour(g), result); }
            if eligible >= 8u { result = over(colour(h), result); }
            last = h;
        }
        if eligible <= REPLAY_WIDTH { break; }
    }
    return result;
}

// Standalone callers have no batch or consumer. Their shader always
// supplies the inline implementation of defer_replay.
fn ordered(start: Cursor) -> vec4f {
    var deferred = false;
    return order_sample(start, vec2u(0u), &deferred);
}

fn order_sample(start: Cursor, job: vec2u, deferred: ptr<function, bool>) -> vec4f {
    var a: Key; var b: Key; var c: Key; var d: Key;
    var e: Key; var f: Key; var g: Key; var h: Key;
    var count = 0u;
    var cursor = start;
    loop {
        let key = next_key(&cursor);
        if key.depth < 0. { break; }
        if count == 8u {
            if defer_replay(job) {
                *deferred = true;
                return vec4f(0.);
            }
            if FRONT_REPLAY { return nearest_first(start); }
            if REPLAY_WIDTH > 1u { return grouped_replay(start); }
            return deep(start);
        }
        switch count {
            case 0u: { a = key; }
            case 1u: { b = key; }
            case 2u: { c = key; }
            case 3u: { d = key; }
            case 4u: { e = key; }
            case 5u: { f = key; }
            case 6u: { g = key; }
            default: { h = key; }
        }
        count++;
    }

    // Sort pairs, then minima and maxima, then the two middle keys.
    // Omit every comparator touching an absent key on shorter stacks.
    if count == 0u { return vec4f(0.); }
    if count >= 2u { compare_keys(&a, &b); }
    if count >= 4u { compare_keys(&c, &d); }
    if count >= 3u { compare_keys(&a, &c); }
    if count >= 4u { compare_keys(&b, &d); }
    if count >= 3u { compare_keys(&b, &c); }

    // Batcher odd-even merge. Sort E-H like A-D, then merge the
    // even and odd positions separately and compare adjacent pairs.
    // Unused keys are a suffix and never participate in a comparison.
    if count > 4u {
        if count >= 6u { compare_keys(&e, &f); }
        if count == 8u { compare_keys(&g, &h); }
        if count >= 7u { compare_keys(&e, &g); }
        if count == 8u { compare_keys(&f, &h); }
        if count >= 7u { compare_keys(&f, &g); }

        compare_keys(&a, &e);
        if count >= 7u { compare_keys(&c, &g); }
        compare_keys(&c, &e);
        if count >= 6u { compare_keys(&b, &f); }
        if count == 8u { compare_keys(&d, &h); }
        if count >= 6u { compare_keys(&d, &f); }

        compare_keys(&b, &c);
        compare_keys(&d, &e);
        if count >= 7u { compare_keys(&f, &g); }
    }

    var result = colour(a);
    if count >= 2u { result = over(colour(b), result); }
    if count >= 3u { result = over(colour(c), result); }
    if count >= 4u { result = over(colour(d), result); }
    if count >= 5u { result = over(colour(e), result); }
    if count >= 6u { result = over(colour(f), result); }
    if count >= 7u { result = over(colour(g), result); }
    if count == 8u { result = over(colour(h), result); }
    return result;
}

// Word pair zero is reserved for the final whole-view overflow check.
fn output_index(p: vec2u, lane: u32) -> u32 {
    return 1u + (p.y * textureDimensions(opaque).x + p.x) * 4u + lane;
}
@compute @workgroup_size(8,8,1)
fn resolve(@builtin(global_invocation_id) id: vec3u) {
    // Four consecutive z slices resolve the MSAA samples of one tile.
    let slot = id.z / 4u;
    let lane = id.z % 4u;
    let p = tile.origins[slot] + id.xy;
    // @prepare_workgroup
    if any(p >= textureDimensions(opaque)) { return; }
    let head = atomicLoad(&tile.heads[slot * 1024u + (id.y * 16u + id.x) * 4u + lane]);
    let index = output_index(p, lane);
    var deferred = false;
    let c = order_sample(begin_sample(vec3u(p, lane), head), vec2u(index, head), &deferred);
    if !deferred { write_sample(index, c); }
}

fn write_sample(index: u32, c: vec4f) {
    output[index] = vec2u(pack2x16float(c.rg), pack2x16float(c.ba));
}

@group(0) @binding(5) var<storage, read> finished: array<vec2u>;

@vertex
fn fullscreen(@builtin(vertex_index) v: u32) -> @builtin(position) vec4f {
    let p = array(vec2f(-1.,-1.), vec2f(3.,-1.), vec2f(-1.,3.));
    return vec4f(p[v], 0., 1.);
}

@fragment
fn blend(@builtin(position) p: vec4f, @builtin(sample_index) lane: u32) -> @location(0) vec4f {
    if finished[0].x != 0u { discard; }
    let packed = finished[output_index(vec2u(p.xy), lane)];
    return vec4f(unpack2x16float(packed.x), unpack2x16float(packed.y));
}
