// Deliver the computed four lanes to the same RGBA16F target as Classic.
@group(0) @binding(0) var<storage, read> pixels: array<vec2u>;
@group(0) @binding(1) var<uniform> width: u32;

@vertex
fn fullscreen(@builtin(vertex_index) v: u32) -> @builtin(position) vec4f {
    return vec4f(vec2f(f32((v<<1u)&2u),f32(v&2u))*2.-1.,0.,1.);
}

@fragment
fn composite(@builtin(position) p: vec4f, @builtin(sample_index) lane: u32) -> @location(0) vec4f {
    let word = pixels[(u32(p.y)*width+u32(p.x))*4u+lane];
    return vec4f(unpack2x16float(word.x),unpack2x16float(word.y));
}
