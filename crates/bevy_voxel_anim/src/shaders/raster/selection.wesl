// Enhanced selection runs after Standard and before the private fade.
// Coordinates are relative to the camera except for the final scissor.
struct Settings {
    origin: vec2<u32>,
    extent: vec2<u32>, // half-resolution work rectangle
    size: vec2<u32>,
    tag: u32, // selection bits in the Standard depth word
    radius: f32,
    tint: vec4<f32>, // linear, premultiplied by strength
    viewport: vec2<u32>,
    limit: vec2<u32>, // exclusive full-resolution end, including odd scissor sizes
    fade: f32, // positive only for the selected private surface
    save_ink: u32, // save coverage before another owner reuses scratch
    near_plane: f32,
    paired: u32,
    page: vec4<u32>,
}
@group(0) @binding(0) var<uniform> cfg: Settings;
@group(0) @binding(1) var<storage, read> ink: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read_write> field: array<vec2<u32>>;
@if(HARDWARE) @group(0) @binding(3) var depths: texture_depth_multisampled_2d;
@if(!HARDWARE) @group(0) @binding(3) var<storage, read> hits: array<vec2<u32>>;
const TAG_MASK: u32 = 0xc0000000u;

fn address(p: vec2<u32>, lane: u32) -> u32 {
    let tile = (p.y / 8u) * ((cfg.size.x + 7u) / 8u) + p.x / 8u;
    return (tile * 64u + (p.y % 8u) * 8u + p.x % 8u) * 4u + lane;
}
// Only filtered winners move into compact storage. Seed depth still uses
// the full-view raw address. A glow can extend well beyond its actor page.
fn read_ink(p: vec2<u32>, full: u32) -> vec2<u32> {
    let page = cfg.page;
    if page.z == 0u { return ink[full]; }
    let tile = p / 8u - page.xy;
    let extent = vec2<u32>(page.z & 65535u, page.z >> 16u);
    if any(tile >= extent) { return vec2<u32>(0u); }
    return ink[page.w + (tile.y * extent.x + tile.x) * 256u + full % 256u];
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
    var owned = 0u;
    for (var i = 0u; i < 4u; i++) {
        let p = cfg.origin + id.xy * 2u + vec2<u32>(i & 1u, i >> 1u);
        if any(p >= cfg.size) { continue; }
        for (var s = 0u; s < 4u; s++) {
            let at = address(p, s);
            let surface = read_ink(p, at);
            let depth = surface.x & ~TAG_MASK;
            // The private pass contains a single actor and has no opaque slot.
            if surface.y == 0u || (cfg.fade == 0. && (surface.x & TAG_MASK) != cfg.tag) { continue; }
            owned |= 1u << (4u*i + s);
            if depth <= z { continue; }
            // An exterior ring has no matching raw body at its depth,
            // even when it has displaced another character's body.
            @if(HARDWARE) {
                let raw = textureLoad(depths, vec2<i32>(p), i32(s));
                if bitcast<u32>(raw) == depth { z = depth; }
            }
            @if(!HARDWARE) {
                let hit = hits[at];
                if hit.y != 0u && hit.x == depth { z = depth; }
            }
        }
    }
    field[index_of(id.xy, 0u)] = vec2<u32>(id.x | (id.y << 16u), z);
    // High reuses its Standard attachments for the private pass. Save all
    // 2 x 2 x 4 ownership bits (including exterior ink) before that happens.
    if cfg.save_ink != 0u { field[index_of(id.xy, 2u)].y = owned; }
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
        if cfg.paired != 0u {
            // Wide C2 keeps a soft silhouette independent of the blurred
            // intensity. Page 2.y may already hold the opaque ink mask.
            let mask = 1. - smoothstep(0.8, 1.5, sqrt(t));
            field[index_of(p, 2u)].x = bitcast<u32>(mask);
        }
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
    // Reverse Z. A near tap must not pull a farther tap through a wall.
    // Use the farthest contributing seed for the combined coverage.
    var z = bitcast<u32>(1.);
    for (var i = -3; i <= 3; i++) {
        let q = vec2<u32>(clamp(vec2<i32>(p) + axis*i, vec2<i32>(0), vec2<i32>(cfg.extent)-1));
        let v = field[index_of(q, src)];
        let weight = array<f32,7>(1.,6.,15.,20.,15.,6.,1.)[i+3];
        let a = bitcast<f32>(v.x);
        sum += a * weight;
        if a > 0. { z = min(z,v.y); }
    }
    field[index_of(p, 1u-src)] = vec2<u32>(bitcast<u32>(sum/64.), z);
}
@compute @workgroup_size(8,8)
fn horizontal(@builtin(global_invocation_id) id: vec3<u32>) { blur(id.xy, vec2<i32>(1,0), 0u); }
@compute @workgroup_size(8,8)
fn vertical(@builtin(global_invocation_id) id: vec3<u32>) { blur(id.xy, vec2<i32>(0,1), 1u); }

@group(0) @binding(5) var<storage, read> filtered: array<vec2<u32>>;
@if(PAIR) @group(0) @binding(6) var<uniform> other: Settings;
@if(PAIR) @group(0) @binding(7) var<storage, read> second_field: array<vec2<u32>>;
@if(PAIR) @group(0) @binding(8) var scene: texture_depth_multisampled_2d;
struct Triangle {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) layer: u32,
}
@vertex
fn triangle(@builtin(vertex_index) i: u32, @builtin(instance_index) layer: u32) -> Triangle {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return Triangle(vec4<f32>(xy, 0., 1.), layer);
}
struct Halo {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}
fn contribution(p: vec2<u32>, style: Settings, second: bool, surface: vec2<u32>, lane: u32) -> Halo {
    // Never tint the selected actor's own body or its final contour.
    var opaque = surface;
    if style.fade > 0. && style.save_ink == 0u {
        if surface.y != 0u { return Halo(); }
    }
    @if(PAIR) if style.save_ink != 0u {
        let local = p - style.origin;
        let cell = local / 2u;
        let at = (2u * style.extent.y + cell.y) * style.extent.x + cell.x;
        var mask: u32;
        if second { mask = second_field[at].y; } else { mask = filtered[at].y; }
        let bit = ((local.y & 1u) * 2u + (local.x & 1u)) * 4u + lane;
        if (mask & (1u << bit)) != 0u { return Halo(); }
        // The bound ink buffer now holds private samples. Hardware still
        // tests opaque depth. The private surface attenuates us once later.
        opaque = vec2<u32>(0u);
    }
    if (opaque.x & TAG_MASK) == style.tag { return Halo(); }
    let uv = (vec2<f32>(p - style.origin) + 0.5) * 0.5 - 0.5;
    let f = fract(uv);
    var a = 0.;
    var z = bitcast<u32>(1.);
    for (var i = 0u; i < 4u; i++) {
        let d = vec2<u32>(i & 1u, i >> 1u);
        let q = vec2<u32>(clamp(floor(uv) + vec2<f32>(d), vec2<f32>(0.), vec2<f32>(style.extent)-1.));
        let index = q.y * style.extent.x + q.x;
        var v: vec2<u32>;
        @if(PAIR) if second { v = second_field[index]; } else { v = filtered[index]; }
        @if(!PAIR) v = filtered[index];
        let weight = select(1.-f, f, d != vec2<u32>(0u));
        let amount = bitcast<f32>(v.x) * weight.x * weight.y;
        a += amount;
        if amount > 0. { z = min(z, v.y); }
    }
    // Only a strictly nearer halo may paint over another actor. Hardware
    // still tests the returned depth against the opaque scene per sample.
    if a <= 0. || (opaque.y != 0u && (opaque.x & ~TAG_MASK) >= z) { return Halo(); }
    return Halo(style.tint * a, bitcast<f32>(z));
}

fn attenuate(h: Halo, style: Settings) -> Halo {
    return Halo(h.colour * select(1., style.fade, style.fade > 0.), h.depth);
}

// Reconstruct the nearer owner's unblurred mask on the same grid as
// contribution(). Release it smoothly when selection strength reaches zero.
@if(PAIR)
fn footprint(p: vec2<u32>, style: Settings, second: bool) -> f32 {
    let uv = (vec2<f32>(p - style.origin) + 0.5) * 0.5 - 0.5;
    let f = fract(uv);
    var mask = 0.;
    for (var i = 0u; i < 4u; i++) {
        let d = vec2<u32>(i & 1u, i >> 1u);
        let q = vec2<u32>(clamp(floor(uv) + vec2<f32>(d), vec2<f32>(0.), vec2<f32>(style.extent)-1.));
        let index = (2u * style.extent.y + q.y) * style.extent.x + q.x;
        var v: u32;
        if second { v = second_field[index].x; } else { v = filtered[index].x; }
        let weight = select(1.-f, f, d != vec2<u32>(0u));
        mask += bitcast<f32>(v) * weight.x * weight.y;
    }
    return clamp(mask, 0., 1.) * smoothstep(0., 0.1, style.tint.a);
}

@if(PAIR)
fn wide_c2(p: vec2<u32>, a: Halo, b: Halo) -> Halo {
    // Infinite reverse-Z perspective. Positive gap means A is closer.
    let gap = cfg.near_plane / b.depth - cfg.near_plane / a.depth;
    let confidence = smoothstep(0., 5., abs(gap));
    var ca = a.colour;
    var cb = b.colour;
    if gap > 0. {
        cb *= 1. - confidence * footprint(p, cfg, false);
    } else if gap < 0. {
        ca *= 1. - confidence * footprint(p, other, true);
    }
    // Union opacity, with at most a 4:1 preference for the nearer tint.
    let bias = 0.6 * sign(gap) * smoothstep(0., 50., abs(gap));
    let alpha = ca.a + cb.a - ca.a * cb.a;
    let weighted = ca * (1. + bias) + cb * (1. - bias);
    var joined = vec4<f32>(weighted.rgb * (alpha / weighted.a), alpha);
    // Fade towards the surviving glow, releasing suppression along with
    // the private owner. Its body still attenuates the rear glow later.
    if cfg.fade > 0. { joined = mix(b.colour, joined, cfg.fade); }
    if other.fade > 0. { joined = mix(a.colour, joined, other.fade); }
    return Halo(joined, max(a.depth, b.depth));
}

// Each draw is clipped to its own field. Join only where both owners
// pass the same scene sample, otherwise retain independent depth tests.
@if(PAIR)
fn ordered(p: vec2<u32>, layer: u32, surface: vec2<u32>, lane: u32) -> Halo {
    if any(p < other.origin) || any(p >= other.limit) { return attenuate(contribution(p, cfg, false, surface, lane), cfg); }
    if any(p < cfg.origin) || any(p >= cfg.limit) { return attenuate(contribution(p, other, true, surface, lane), other); }
    let a = contribution(p, cfg, false, surface, lane);
    let b = contribution(p, other, true, surface, lane);
    if a.colour.a > 0. && b.colour.a > 0. {
        let z = textureLoad(scene, vec2<i32>(p + cfg.viewport), i32(lane));
        if min(a.depth, b.depth) >= z {
            if layer == 0u { return Halo(); }
            return wide_c2(p, a, b);
        }
    }
    // Reverse Z. At equal depth the later root draws last.
    if (a.depth > b.depth) == (layer == 0u) { return attenuate(b, other); }
    return attenuate(a, cfg);
}

@fragment
fn halo(input: Triangle, @builtin(sample_index) lane: u32) -> Halo {
    let p = vec2<u32>(input.pos.xy) - cfg.viewport;
    // A pair spanning private passes tests its saved ownership masks.
    var surface = vec2<u32>(0u);
    if cfg.save_ink == 0u { surface = read_ink(p, address(p, lane)); }
    @if(PAIR) let result = ordered(p, input.layer, surface, lane);
    @if(!PAIR) let result = attenuate(contribution(p, cfg, false, surface, lane), cfg);
    if result.colour.a <= 0. { discard; }
    return result;
}
