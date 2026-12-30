// Enhanced selection runs after Standard and before the private fade.
// Coordinates are relative to the camera except for the final scissor.
struct Settings {
    origin: vec2<u32>,
    extent: vec2<u32>, // half-resolution work rectangle
    size: vec2<u32>,
    actor: u32, // one-based hardware slot or compute draw
    radius: f32,
    tint: vec4<f32>, // linear, premultiplied by strength
    viewport: vec2<u32>,
}
@group(0) @binding(0) var<uniform> cfg: Settings;
@group(0) @binding(1) var<storage, read> ink: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read_write> field: array<vec2<u32>>;
@if(HARDWARE) @group(0) @binding(3) var owners: texture_multisampled_2d<u32>;
@if(HARDWARE) @group(0) @binding(4) var depths: texture_depth_multisampled_2d;
@if(!HARDWARE) @group(0) @binding(3) var<storage, read> hits: array<vec2<u32>>;
@if(!HARDWARE) @group(0) @binding(4) var<storage, read> sources: array<vec2<u32>>;

fn address(p: vec2<u32>, lane: u32) -> u32 {
    let tile = (p.y / 8u) * ((cfg.size.x + 7u) / 8u) + p.x / 8u;
    return (tile * 64u + (p.y % 8u) * 8u + p.x % 8u) * 4u + lane;
}
fn index_of(p: vec2<u32>, page: u32) -> u32 {
    return (page * cfg.extent.y + p.y) * cfg.extent.x + p.x;
}

// Downsample ownership, never colours. Pick the nearest visible body
// sample in each 2x2 block. Exterior ink itself must not seed the halo.
@compute @workgroup_size(8, 8)
fn seed(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= cfg.extent) { return; }
    var z = 0u;
    for (var i = 0u; i < 4u; i++) {
        let p = cfg.origin + id.xy * 2u + vec2<u32>(i & 1u, i >> 1u);
        if any(p >= cfg.size) { continue; }
        for (var s = 0u; s < 4u; s++) {
            let at = address(p, s);
            let surface = ink[at];
            if surface.y == 0u || surface.x <= z { continue; }
            @if(HARDWARE) {
                let owner = textureLoad(owners, vec2<i32>(p), i32(s)).x >> 16u;
                let depth = textureLoad(depths, vec2<i32>(p), i32(s));
                if owner == cfg.actor && bitcast<u32>(depth) == surface.x { z = surface.x; }
            }
            @if(!HARDWARE) {
                let hit = hits[at];
                if hit.y != 0u && hit.x == surface.x && sources[(hit.y-1u)>>1u].x + 1u == cfg.actor {
                    z = surface.x;
                }
            }
        }
    }
    field[index_of(id.xy, 0u)] = vec2<u32>(id.x | (id.y << 16u), z);
}

// The two pages alternate between dispatches. Zero reverse depth is
// invalid. Equal Euclidean distances favour the nearer seed.
fn jump(p: vec2<u32>, stride: i32, src: u32) {
    if any(p >= cfg.extent) { return; }
    var best = vec2<u32>(0u);
    var least = 1e10;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = vec2<u32>(vec2<i32>(p) + vec2<i32>(x,y) * stride);
            if any(q >= cfg.extent) { continue; }
            let v = field[index_of(q, src)];
            if v.y == 0u { continue; }
            let d = vec2<f32>(vec2<u32>(v.x & 65535u, v.x >> 16u)) - vec2<f32>(p);
            let d2 = dot(d, d);
            if d2 < least || (d2 == least && v.y > best.y) {
                best = v;
                least = d2;
            }
        }
    }
    if stride == 1 {
        let t = 4.0 * least / (cfg.radius * cfg.radius);
        best.x = bitcast<u32>(select(0., exp(-3.2 * t), t <= 1.));
    }
    field[index_of(p, 1u-src)] = best;
}
@compute @workgroup_size(8,8)
fn jump8(@builtin(global_invocation_id) id: vec3<u32>) { jump(id.xy, 8, 0u); }
@compute @workgroup_size(8,8)
fn jump4(@builtin(global_invocation_id) id: vec3<u32>) { jump(id.xy, 4, 1u); }
@compute @workgroup_size(8,8)
fn jump2(@builtin(global_invocation_id) id: vec3<u32>) { jump(id.xy, 2, 0u); }
@compute @workgroup_size(8,8)
fn jump1(@builtin(global_invocation_id) id: vec3<u32>) { jump(id.xy, 1, 1u); }

// Blur scalar coverage only. Straight RGB and solid ink never enter the filter.
// The seven binomial weights sum to 64. Each tap spans two screen pixels.
fn blur(p: vec2<u32>, axis: vec2<i32>, src: u32) {
    if any(p >= cfg.extent) { return; }
    var sum = 0.;
    var z = 0u;
    for (var i = -3; i <= 3; i++) {
        let q = vec2<u32>(clamp(vec2<i32>(p) + axis*i, vec2<i32>(0), vec2<i32>(cfg.extent)-1));
        let v = field[index_of(q, src)];
        let weight = array<f32,7>(1.,6.,15.,20.,15.,6.,1.)[i+3];
        let a = bitcast<f32>(v.x);
        sum += a * weight;
        if a > 0. { z = max(z,v.y); }
    }
    field[index_of(p, 1u-src)] = vec2<u32>(bitcast<u32>(sum/64.), z);
}
@compute @workgroup_size(8,8)
fn horizontal(@builtin(global_invocation_id) id: vec3<u32>) { blur(id.xy, vec2<i32>(1,0), 0u); }
@compute @workgroup_size(8,8)
fn vertical(@builtin(global_invocation_id) id: vec3<u32>) { blur(id.xy, vec2<i32>(0,1), 1u); }

@group(0) @binding(5) var<storage, read> filtered: array<vec2<u32>>;
@vertex
fn triangle(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
struct Halo {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}
@fragment
fn halo(@builtin(position) pos: vec4<f32>, @builtin(sample_index) lane: u32) -> Halo {
    let p = vec2<u32>(pos.xy) - cfg.viewport;
    if ink[address(p, lane)].y != 0u { discard; }
    let uv = (vec2<f32>(p - cfg.origin) + 0.5) * 0.5 - 0.5;
    let f = fract(uv);
    var a = 0.;
    var z = 0u;
    for (var i = 0u; i < 4u; i++) {
        let d = vec2<u32>(i & 1u, i >> 1u);
        let q = vec2<u32>(clamp(floor(uv) + vec2<f32>(d), vec2<f32>(0.), vec2<f32>(cfg.extent)-1.));
        let v = filtered[index_of(q, 0u)];
        let weight = select(1.-f, f, d != vec2<u32>(0u));
        let amount = bitcast<f32>(v.x) * weight.x * weight.y;
        a += amount;
        if amount > 0. { z = max(z, v.y); }
    }
    if a <= 0. { discard; }
    return Halo(cfg.tint * a, bitcast<f32>(z));
}
