// Identical projection, clipping and sample grid for direct traversal and
// tile binning. Screen coordinates are unsigned 1/256 pixel units.
struct Draw {
    clip_from_world: mat4x4<f32>,
    world_from_local: mat4x4<f32>,
    size: vec2<u32>,
    point_start: u32,
    // Staged draws index the centre page. Fused draws use this word for
    // the number of footprints emitted by one point invocation.
    centre_start_or_layers: u32,
    count: u32,
    flags: u32,
    phase: u32,
    rank_start: u32,
    // World-space forward vector scaled by the outline depth bias.
    outline_shift: vec3<f32>,
    outline_color: u32,
    right: vec3<f32>,
    widths: u32,
    up: vec3<f32>,
    samples: u32,
}

@if(!DRAW_TABLE)
@group(0) @binding(0) var<uniform> draw: Draw;
// The table projector selects one row per invocation before calling the
// same projection and colour functions used by the uniform path.
@if(DRAW_TABLE)
var<private> draw: Draw;
@group(0) @binding(1) var<storage, read> centres: array<vec4<f32>>;
fn depth_in_range(clip: vec4<f32>) -> bool {
    // Reject non-finite components before division or integer conversion.
    let exponent = bitcast<vec4<u32>>(clip) & vec4<u32>(0x7f800000u);
    return all(exponent != vec4<u32>(0x7f800000u)) && clip.w > 0.0
        && clip.z >= 0.0 && clip.z <= clip.w;
}

fn biased_z(clip: vec4<f32>, world: vec4<f32>, outline: bool) -> f32 {
    if outline && any(draw.outline_shift != vec3<f32>(0.0)) {
        // Match Classic's depth bias without moving the projected centre.
        let biased = draw.clip_from_world * (world + vec4<f32>(draw.outline_shift, 0.0));
        if biased.w > 0.0 {
            return clamp((biased.z / biased.w) * clip.w, 0.0, clip.z);
        }
    }
    return clip.z;
}

// Plan 18's Vulkan and DX12 sample positions in 1/256 pixel units.
// A pixel owns its top and left boundaries. The shared quad diagonal is
// internal, so no triangle edge products or width cutoffs are needed here.
const locations = array<vec2<u32>, 4>(
    vec2<u32>(96, 32), vec2<u32>(224, 96), vec2<u32>(32, 160), vec2<u32>(160, 224),
);

fn screen(clip: vec4<f32>) -> vec2<u32> {
    let extent = vec2<f32>(draw.size) * 0.5;
    let xy = fma(clip.xy / clip.w, vec2<f32>(extent.x, -extent.y), extent);
    // Clip in floating point before converting very large coordinates.
    return vec2<u32>(round(clamp(xy, vec2<f32>(0.0), vec2<f32>(draw.size)) * 256.0));
}

fn sample_xy(pixel: vec2<u32>, lane: u32) -> vec2<u32> {
    return pixel * 256u + select(vec2<u32>(128u), locations[lane], draw.samples == 4u);
}

// Common 24-byte projected record for packed and static input.
struct Candidate {
    lo: vec2<u32>,
    hi: vec2<u32>,
    depth: u32,
    color: u32,
}

struct Square {
    lo: vec2<u32>,
    hi: vec2<u32>,
    depth: u32,
}

// The main-only variant supplies linear RGB8 in phase and a height
// interval in outline_shift.xy. Preserve coverage even for zero alpha:
// deeper points from the same owner must not become visible.
fn point_appearance(packed: u32, local_y: f32) -> u32 {
    let colour = unpack4x8unorm(packed);
    let tint = unpack4x8unorm(draw.phase).rgb;
    let band = draw.outline_shift.xy;
    var alpha = colour.a;
    if band.y > band.x {
        alpha *= 1.0 - smoothstep(band.x, band.y, local_y);
    }
    return pack4x8unorm(vec4<f32>(colour.rgb * tint, alpha));
}

fn project_square(i: u32, layer: u32) -> Square {
    let world = draw.world_from_local * centres[draw.centre_start_or_layers + i];
    return square_at(world, layer);
}

fn clip_position(world: vec4<f32>) -> vec4<f32> {
    return draw.clip_from_world * world;
}

fn square_at(world: vec4<f32>, layer: u32) -> Square {
    let clip = clip_position(world);
    // View-parallel squares have constant depth. A centre outside XY can
    // still cover samples. Clip the projected corners instead of the centre.
    if !depth_in_range(clip) { return Square(); }
    let outline = layer == 1u;
    let width = unpack2x16float(draw.widths)[layer] * 0.1;
    let corner = vec4<f32>((draw.up - draw.right) * (0.5 * width), 0.0);
    let lo = screen(clip_position(world + corner));
    let hi = screen(clip_position(world - corner));
    if any(hi <= lo) { return Square(); }
    let depth = bitcast<u32>(biased_z(clip, world, outline) / clip.w) & 0x7fffffffu;
    return Square(lo, hi, depth);
}
