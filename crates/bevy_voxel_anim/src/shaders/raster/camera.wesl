// Standard presents the opaque view in a dense grid of 8 px tiles. Convert
// attachment coordinates to local pixels only at the view boundary.
struct Rect { origin: vec2<u32>, size: vec2<u32> }
@group(0) @binding(0) var<uniform> rect: Rect;
@group(0) @binding(1) var scene: texture_depth_multisampled_2d;
@group(0) @binding(2) var<storage, read_write> opaque: array<f32>;
@group(0) @binding(3) var<storage, read> winners: array<vec2<u32>>;

@compute @workgroup_size(8, 8)
fn snapshot(@builtin(global_invocation_id) p: vec3<u32>) {
    if any(p.xy >= rect.size) { return; }
    let first = (p.y * rect.size.x + p.x) * 4u;
    for (var i = 0u; i < 4u; i++) {
        opaque[first + i] = textureLoad(scene, vec2<i32>(p.xy + rect.origin), i32(i));
    }
}

@vertex
fn triangle(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}

@if(FADE) @group(0) @binding(4) var<uniform> opacity: f32;

struct Surface {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn surface(@builtin(position) pos: vec4<f32>, @builtin(sample_index) lane: u32) -> Surface {
    let p = vec2<u32>(pos.xy) - rect.origin;
    if any(p >= rect.size) { discard; }
    let tile = (p.y / 8u) * ((rect.size.x + 7u) / 8u) + p.x / 8u;
    let hit = winners[(tile * 64u + (p.y % 8u) * 8u + p.x % 8u) * 4u + lane];
    if hit.y == 0u { discard; }
    @if(FADE) {
        let colour = unpack4x8unorm(hit.y);
        let alpha = colour.a * opacity;
        return Surface(vec4<f32>(colour.rgb * alpha, alpha), bitcast<f32>(hit.x));
    }
    // Only the opaque pass can carry selection tags from contours.
    @if(!FADE) return Surface(unpack4x8unorm(hit.y), bitcast<f32>(hit.x & 0x3fffffffu));
}
