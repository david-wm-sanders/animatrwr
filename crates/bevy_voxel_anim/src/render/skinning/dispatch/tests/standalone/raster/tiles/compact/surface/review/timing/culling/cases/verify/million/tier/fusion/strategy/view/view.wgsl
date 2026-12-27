// One actor, 8x8 winner tiles. Colour and depth still belong to individual
// samples. The control and the late pass use exactly the same fragment lookup.
struct Rect { origin: vec2<u32>, size: vec2<u32> }
@group(0) @binding(0) var<uniform> rect: Rect;
@group(0) @binding(1) var<storage, read> heads: array<u32>;
@group(0) @binding(2) var<storage, read> winners: array<vec2<u32>>;
@group(0) @binding(3) var scene: texture_depth_multisampled_2d;
@group(0) @binding(4) var<storage, read_write> opaque: array<f32>;

// Bridge Bevy's current MSAA attachment to the existing Stage 8 depth input.
// Coordinates in the rasteriser start at the physical viewport's top left.
@compute @workgroup_size(8, 8)
fn snapshot(@builtin(global_invocation_id) p: vec3<u32>) {
    if any(p.xy >= rect.size) { return; }
    let first = (p.y * rect.size.x + p.x) * 4u;
    for (var i = 0u; i < 4u; i++) {
        opaque[first + i] = textureLoad(scene, vec2<i32>(p.xy + rect.origin), i32(i));
    }
}

@group(0) @binding(5) var single_depth: texture_depth_2d;

@compute @workgroup_size(8, 8)
fn snapshot_single(@builtin(global_invocation_id) p: vec3<u32>) {
    if any(p.xy >= rect.size) { return; }
    let first = (p.y * rect.size.x + p.x) * 4u;
    let z = textureLoad(single_depth, vec2<i32>(p.xy + rect.origin), 0);
    for (var i = 0u; i < 4u; i++) { opaque[first+i] = z; }
}

@vertex
fn triangle(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}

struct Surface {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn surface(@builtin(position) pos: vec4<f32>, @builtin(sample_index) lane: u32) -> Surface {
    return lookup(pos, lane);
}

@fragment
fn surface_single(@builtin(position) pos: vec4<f32>) -> Surface {
    return lookup(pos, 0u);
}

// A constant half-opacity replay checks occlusion against already written
// opaque voxel depth. Live routing uses live_fade below.
@fragment
fn fade(@builtin(position) pos: vec4<f32>, @builtin(sample_index) lane: u32) -> Surface {
    let hit = lookup(pos, lane);
    let alpha = hit.colour.a * 0.5;
    return Surface(vec4<f32>(hit.colour.rgb * alpha, alpha), hit.depth);
}

fn address(p: vec2<u32>, lane: u32) -> u32 {
    if any(p >= rect.size) { return 0xffffffffu; }
    let tile = p / 8u;
    let head = heads[tile.y * ((rect.size.x + 7u) / 8u) + tile.x];
    if head == 0u { return 0xffffffffu; }
    let local = p % 8u;
    return ((head - 1u) * 64u + local.y * 8u + local.x) * 4u + lane;
}

fn lookup(pos: vec4<f32>, lane: u32) -> Surface {
    let index = address(vec2<u32>(pos.xy) - rect.origin, lane);
    if index == 0xffffffffu { discard; }
    let key = winners[index];
    if key.y == 0u { discard; }
    return Surface(unpack4x8unorm(key.y), bitcast<f32>(key.x));
}

// Stage 9.3. One already skinned, model-local Y per point. Keep the
// factor separate from ownership so a faded surface never reveals its
// own interior. Uniform opacity and proximity share the same multiplier.
@group(0) @binding(6) var<uniform> effect: vec4<f32>;
@group(0) @binding(7) var<storage,read> hits: array<vec2<u32>>;
@group(0) @binding(8) var<storage,read> centres: array<vec4<f32>>;
@group(0) @binding(9) var<storage,read> points: array<vec2<u32>>;

fn owner(p: vec2<u32>, lane: u32, depth: u32) -> u32 {
    // Internal lines retain the body depth. For an exterior line, recover
    // the nearest source at the contour's selected depth. Use row-major
    // order for a tie. Never borrow another actor's height or alpha.
    let centre = hits[address(p, lane)];
    if centre.y != 0u { return centre.y; }
    var best = 17;
    var id = 0u;
    for (var y = -4; y <= 4; y++) {
        for (var x = -4; x <= 4; x++) {
            let d = x*x + y*y;
            if d >= best { continue; }
            let q = vec2<u32>(vec2<i32>(p)+vec2<i32>(x,y));
            let index = address(q,lane);
            if index == 0xffffffffu { continue; }
            let src = hits[index];
            if src.x == depth && src.y != 0u { id = src.y; best = d; }
        }
    }
    return id;
}

// The opaque path writes colour and depth for every covered sample.
// Match its alpha to that coverage too, including the outer ink ring.
@fragment
fn live_solid(@builtin(position) pos: vec4<f32>, @builtin(sample_index) lane: u32) -> Surface {
    let hit = lookup(pos, lane);
    return Surface(vec4<f32>(hit.colour.rgb, 1.0), hit.depth);
}

@fragment
fn live_fade(@builtin(position) pos: vec4<f32>, @builtin(sample_index) lane: u32) -> Surface {
    let hit = lookup(pos, lane);
    let id = owner(vec2<u32>(pos.xy) - rect.origin, lane, bitcast<u32>(hit.depth));
    if id == 0u { discard; }
    let point = (id-1u) >> 1u;
    // Standard presents every covered outline sample as opaque. Fade that
    // same coverage, with the source voxel's alpha applied exactly once.
    var alpha = effect.x * unpack4x8unorm(points[point].y).a;
    if effect.z > 0.0 {
        alpha *= smoothstep(0.0, effect.z, effect.y - centres[point].y);
    }
    if alpha <= 0.0 { discard; }
    return Surface(vec4<f32>(hit.colour.rgb * alpha, alpha), hit.depth);
}

// 9.5. Resolve all actors that reserved this tile, even if the first
// one is hidden. A depth tie goes to the later actor in draw order.
@group(0) @binding(10) var<storage,read> links: array<vec2<u32>>;

fn nearest(pos: vec4<f32>, lane: u32) -> Surface {
    let p = vec2<u32>(pos.xy) - rect.origin;
    let tile = p / 8u;
    var head = heads[tile.y * ((rect.size.x + 7u) / 8u) + tile.x];
    let local = p % 8u;
    let offset = (local.y * 8u + local.x) * 4u + lane;
    var best = vec2<u32>(0u);
    var actor = 0u;
    while head != 0u {
        let slot = head - 1u;
        let link = links[slot];
        let hit = winners[slot * 256u + offset];
        if hit.y != 0u && (hit.x > best.x || (hit.x == best.x && link.x >= actor)) {
            best = hit;
            actor = link.x;
        }
        head = link.y;
    }
    if best.y == 0u { discard; }
    return Surface(unpack4x8unorm(best.y), bitcast<f32>(best.x));
}

@fragment
fn grid(@builtin(position) pos: vec4<f32>, @builtin(sample_index) lane: u32) -> Surface {
    return nearest(pos, lane);
}

@fragment
fn grid_single(@builtin(position) pos: vec4<f32>) -> Surface {
    return nearest(pos, 0u);
}
