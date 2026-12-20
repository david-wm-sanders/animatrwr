// Appended to compute.wgsl. Preserve the same scene depth, surface winners
// and four masked instances for both blends. Only the final resolve variant
// combines all four samples in a single fragment.

struct Obstacle {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn obstacle(@builtin(vertex_index) i: u32) -> Obstacle {
    // With the eye at +12, place one edge through the arms (z=0) and
    // another in front of both (z=5). The green wall sits behind at -5.
    let points = array<vec2<f32>, 6>(
        vec2(-1., -1.), vec2(0.35, -1.), vec2(-0.6, 1.),
        vec2(1., 1.), vec2(-0.45, 1.), vec2(0.75, -1.));
    let front = i >= 3u;
    let depth = 0.1 / select(12., 7., front);
    // 0.21586 linear rounds to sRGB byte 128. A mid-tone exercises decoding.
    let color = select(vec4(0., 0.21586, 1., 1.), vec4(1., 1., 0., 1.), front);
    return Obstacle(vec4(points[i], depth, 1.), color);
}

struct Copies {
    @location(0) camera_a: vec4<f32>,
    @location(1) camera_b: vec4<f32>,
    @location(2) background: vec4<f32>,
    @location(3) native: vec4<f32>,
}

@fragment
fn paint(input: Obstacle) -> Copies {
    return Copies(input.color, input.color, input.color, input.color);
}

@group(0) @binding(1) var background: texture_multisampled_2d<f32>;

fn over_background(p: vec2<u32>, lane: u32) -> vec4<f32> {
    let index = (p.y * textureDimensions(background).x + p.x) * 4u + lane;
    let src = overlay_at(index);
    let dst = textureLoad(background, vec2<i32>(p), i32(lane));
    return src + (1. - src.a) * dst;
}

// Keep hardware resolve. Change only how each sample is composited.
@fragment
fn explicit_blend(input: Input) -> Fragment {
    return Fragment(1u << input.lane, over_background(vec2<u32>(input.pos.xy), input.lane));
}

// Bypass both the fixed-function blend and the intermediate sRGB write.
@fragment
fn linear_resolve(input: Input) -> @location(0) vec4<f32> {
    let p = vec2<u32>(input.pos.xy);
    var sum = vec4<f32>(0.);
    for (var i = 0u; i < 4u; i++) {
        sum += over_background(p, i);
    }
    return sum * 0.25;
}

// Read the stored multisample colours independently of their resolves.
@group(0) @binding(2) var native_color: texture_multisampled_2d<f32>;
@group(0) @binding(3) var explicit_color: texture_multisampled_2d<f32>;
struct Colors {
    background: vec4<f32>,
    native: vec4<f32>,
    explicit_color: vec4<f32>,
}
@group(0) @binding(5) var<storage, read_write> samples: array<Colors>;

@compute @workgroup_size(8, 8)
fn inspect(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = vec2<i32>(id.xy);
    let index = (id.y * textureDimensions(background).x + id.x) * 4u;
    for (var i = 0; i < 4; i++) {
        samples[index + u32(i)] = Colors(textureLoad(background, p, i),
            textureLoad(native_color, p, i), textureLoad(explicit_color, p, i));
    }
}
