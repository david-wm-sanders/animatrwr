import bevy_animated_pointclouds::shaders::formats::voxel8::{VoxelPoint8, voxel_bone};
import bevy_animated_pointclouds::shaders::common::colour::{constraint_color, use_bone_color};

// Only the private attachments are sampled. The hardware depth test compares
// the winning layer with the active opaque scene at the same MSAA position.
@group(0) @binding(0) var owners: texture_multisampled_2d<u32>;
@group(0) @binding(1) var depths: texture_depth_multisampled_2d;
@group(0) @binding(2) var<storage, read> points: array<VoxelPoint8>;

// Same eight words as composite::parameters. Pooled points and posed centres
// are packed independently. Both use the winner's model-local point index.
struct Surface {
    point_offset: u32,
    outline: u32,
    flags: u32,
    opacity: f32,
    centre_start: u32,
    edge: f32,
    width: f32,
    padding: u32,
}
@group(0) @binding(3) var<uniform> surface: Surface;
@group(0) @binding(4) var<storage, read> centres: array<vec4<f32>>;

// One fullscreen triangle per sample, all in one instanced draw. Using
// sample_index with blending changed resolved edge colours on DX12. A flat
// lane and a one-bit output mask keep the four depth and blend tests separate.
struct Input {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) lane: u32,
}

@vertex
fn triangle(@builtin(vertex_index) i: u32, @builtin(instance_index) lane: u32) -> Input {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Input(vec4<f32>(p * 2. - 1., 0., 1.), lane);
}

struct Output {
    @builtin(sample_mask) mask: u32,
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn composite(input: Input) -> Output {
    let lane = input.lane;
    let pixel = vec2<i32>(input.pos.xy);
    let owner = textureLoad(owners, pixel, i32(lane)).x;
    if owner == 0u { discard; }

    let item = owner - 1u;
    let local_point = item >> 1u;
    let point = points[surface.point_offset + local_point];
    let main = unpack4x8unorm(point.packed_color);
    var rgb = main.rgb;
    var alpha = main.a * surface.opacity;
    // The outline and fill follow the same unbiased, posed local centre.
    // Never discard before ownership is settled, even at zero opacity.
    if surface.width > 0.0 {
        let height = centres[surface.centre_start + local_point].y;
        alpha *= smoothstep(0.0, surface.width, surface.edge - height);
    }
    if (item & 1u) != 0u {
        let outline = unpack4x8unorm(surface.outline);
        rgb = outline.rgb;
        alpha *= outline.a;
    } else if use_bone_color(surface.flags) {
        rgb = constraint_color(voxel_bone(point)).rgb;
    }
    if alpha == 0.0 { discard; }
    return Output(1u << lane, vec4<f32>(rgb * alpha, alpha), textureLoad(depths, pixel, i32(lane)));
}
