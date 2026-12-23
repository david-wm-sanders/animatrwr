// Stage 9D. Shade each retained optional-effect candidate independently.
// The output is a diagnostic premultiplied linear RGBA8 sample per slot.
// It does not replace the independent surfaces used for transparency.
struct Appearance {
    size: vec2<u32>,
    slots: u32,
    pulse: u32,
    tint: vec3<f32>,
    opacity: f32,
    intensity: f32,
}
@group(0) @binding(0) var<uniform> style: Appearance;
@group(0) @binding(1) var<storage, read> seeds: array<u32>;
// Reverse Z bits, one plane for the opaque wall followed by one per cloud.
@group(0) @binding(2) var<storage, read> depths: array<u32>;
@group(0) @binding(3) var<storage, read_write> rgba: array<u32>;

fn paint(word: u32, p: vec2<u32>, lane: u32, index: u32) -> u32 {
    if word == 0xffffffffu { return 0u; }
    let owner = word >> 12u;
    let offset = vec2<i32>(i32(word & 63u), i32((word >> 6u) & 63u)) - 31;
    let q = vec2<u32>(vec2<i32>(p) + offset);
    let plane = style.size.x * style.size.y * 4u;
    let source = (q.y * style.size.x + q.x)*4u + lane;
    let base = (owner+1u)*plane;
    // Reject the owner's interior and a wall in front of the source.
    if depths[base+index] != 0u || depths[base+source] <= depths[index] { return 0u; }
    // Match the five diagnostic widths in owners.wgsl. Only owner 0 pulses.
    let radius = array<u32,5>(style.pulse,2u,5u,3u,4u)[owner];
    let coverage = clamp(f32(radius)+1.0-length(vec2<f32>(offset)),0.0,1.0);
    let alpha = coverage * select(1.0,style.opacity,owner==0u);
    let rgb = select(vec3<f32>(0.1,0.8,1.0),style.tint*style.intensity,owner==0u);
    return pack4x8unorm(vec4<f32>(rgb*alpha,alpha));
}

@compute @workgroup_size(16,16)
fn shade(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= style.size) { return; }
    let index = (id.y*style.size.x+id.x)*4u + id.z;
    for (var k=0u;k<style.slots;k++) {
        let i = index*style.slots+k;
        rgba[i] = paint(seeds[i],id.xy,id.z,index);
    }
}
