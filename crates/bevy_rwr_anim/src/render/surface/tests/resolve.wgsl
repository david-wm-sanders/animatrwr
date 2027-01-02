// Diagonal bands have 0–4 blue samples. Compare the independent surface
// pass's four masked instances with one sample-frequency draw.
struct Input {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) lane: u32,
}
@vertex
fn triangle(@builtin(vertex_index) i: u32, @builtin(instance_index) lane: u32) -> Input {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Input(vec4<f32>(p * 2. - 1., 0., 1.), lane);
}
struct Fragment {
    @builtin(sample_mask) mask: u32,
    @location(0) color: vec4<f32>,
}
fn color(pos: vec4<f32>, lane: u32) -> vec4<f32> {
    let p = vec2<u32>(pos.xy);
    let count = ((p.x + p.y) / 31u) % 5u;
    let blue = select(0., 0.5, lane < count);
    return vec4<f32>(0., 0., blue, blue);
}

@fragment
fn pattern(input: Input) -> Fragment {
    return Fragment(1u << input.lane, color(input.pos, input.lane));
}
@fragment
fn per_sample(input: Input, @builtin(sample_index) lane: u32) -> @location(0) vec4<f32> {
    return color(input.pos, lane);
}

@group(0) @binding(0) var source: texture_multisampled_2d<f32>;
struct Check {
    @location(0) average: vec4<f32>,
    @location(1) blues: vec4<f32>,
}
// textureLoad decodes sRGB. Only the first attachment encodes back to sRGB.
@fragment
fn check(input: Input) -> Check {
    let p = vec2<i32>(input.pos.xy);
    let a = textureLoad(source, p, 0);
    let b = textureLoad(source, p, 1);
    let c = textureLoad(source, p, 2);
    let d = textureLoad(source, p, 3);
    return Check((a + b + c + d) * 0.25, vec4<f32>(a.b, b.b, c.b, d.b));
}

@fragment
fn wall() -> @location(0) vec4<f32> {
    return vec4<f32>(0., 1., 0., 1.);
}
