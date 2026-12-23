// Test-only centre and billboard rasterisers. All draws finish a phase before the next phase
// starts, so depth, owner and colour can never come from different points.
import bevy_voxel_anim::shaders::formats::voxel8::{VoxelPoint8, voxel_bone};
import bevy_voxel_anim::shaders::common::colour::{constraint_color, use_bone_color};

struct Draw {
    clip_from_world: mat4x4<f32>,
    world_from_local: mat4x4<f32>,
    size: vec2<u32>,
    point_start: u32,
    centre_start: u32,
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

// Least-significant word first so both paths share clearing and resolve.
// The packed pass needs only storage atomicMax, never a 64-bit atomic load.
struct Winner {
    owner: atomic<u32>,
    depth: atomic<u32>,
}

@group(0) @binding(0) var<uniform> draw: Draw;
@group(0) @binding(1) var<storage, read> centres: array<vec4<f32>>;
@if(PACKED)
@group(0) @binding(3) var<storage, read_write> keys: array<atomic<u64>>;
@if(!PACKED)
@group(0) @binding(2) var<storage, read> points: array<VoxelPoint8>;
@if(!PACKED)
@group(0) @binding(3) var<storage, read_write> winners: array<Winner>;
@if(!PACKED)
@group(0) @binding(4) var<storage, read_write> colors: array<u32>;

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

@compute @workgroup_size(128)
fn raster(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= draw.count { return; }
    let centre = draw.centre_start + i;
    let world = draw.world_from_local * centres[centre];
    var clip = draw.clip_from_world * world;
    if !depth_in_range(clip) || any(abs(clip.xy) > vec2<f32>(clip.w)) { return; }
    let outline = thread.y == 1u;
    clip.z = biased_z(clip, world, outline);

    // Top-left origin. Reject right/bottom edges, including rounding to size.
    let ndc = clip.xyz / clip.w;
    let screen = (ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5)) * vec2<f32>(draw.size);
    if !(all(screen >= vec2<f32>(0.0)) && all(screen < vec2<f32>(draw.size))) { return; }
    let pixel = u32(screen.y) * draw.size.x + u32(screen.x);
    // Positive float bits sort in reverse-Z order. Canonicalise negative zero.
    let depth = bitcast<u32>(ndc.z) & 0x7fffffffu;
    // GreaterEqual: later draws, then later instances (outline), then
    // later primitives win equal depths. Zero remains empty even at z = 0.
    let rank = draw.rank_start + thread.y * draw.count + i + 1u;
    compete(pixel, depth, rank, i, outline);
}

fn compete(pixel: u32, depth: u32, rank: u32, i: u32, outline: bool) {
    @if(PACKED) {
        atomicMax(&keys[pixel], (u64(depth) << 32u) | u64(rank));
    }
    @if(!PACKED) {
        switch draw.phase {
            case 0u: { atomicMax(&winners[pixel].depth, depth); }
            case 1u: {
                if depth == atomicLoad(&winners[pixel].depth) {
                    atomicMax(&winners[pixel].owner, rank);
                }
            }
            case 2u: {
                if rank == atomicLoad(&winners[pixel].owner) {
                    let point = points[draw.point_start + i];
                    var color = point.packed_color;
                    if use_bone_color(draw.flags) {
                        color = pack4x8unorm(constraint_color(voxel_bone(point)));
                    }
                    colors[pixel] = select(color, draw.outline_color, outline);
                }
            }
            // Profiling control: project each point but avoid competing writes.
            default: { colors[rank - 1u] = depth ^ pixel; }
        }
    }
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

@compute @workgroup_size(128)
fn billboards(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= draw.count { return; }
    let world = draw.world_from_local * centres[draw.centre_start + i];
    let clip = draw.clip_from_world * world;
    // View-parallel squares have constant depth. A centre outside XY can
    // still cover samples. Clip the projected corners instead of the centre.
    if !depth_in_range(clip) { return; }
    let outline = thread.y == 1u;
    let width = unpack2x16float(draw.widths)[thread.y] * 0.1;
    let corner = vec4<f32>((draw.up - draw.right) * (0.5 * width), 0.0);
    let lo = screen(draw.clip_from_world * (world + corner));
    let hi = screen(draw.clip_from_world * (world - corner));
    if any(hi <= lo) { return; }
    let depth = bitcast<u32>(biased_z(clip, world, outline) / clip.w) & 0x7fffffffu;
    let rank = draw.rank_start + thread.y * draw.count + i + 1u;
    let end = (hi + vec2<u32>(255u)) / 256u;
    for (var y = lo.y / 256u; y < end.y; y++) {
        for (var x = lo.x / 256u; x < end.x; x++) {
            let origin = vec2<u32>(x, y) * 256u;
            let first = (y * draw.size.x + x) * draw.samples;
            for (var lane = 0u; lane < draw.samples; lane++) {
                let p = origin + select(vec2<u32>(128u), locations[lane], draw.samples == 4u);
                if all(p >= lo) && all(p < hi) {
                    compete(first + lane, depth, rank, i, outline);
                }
            }
        }
    }
}

// Hardware control. Keep the same posed centres and draw order, but let the
// triangle rasteriser clip the vertices, test depth and choose sample owners.
struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) owner: u32,
}

@vertex
fn quad(@builtin(vertex_index) v: u32, @builtin(instance_index) layer: u32) -> Vertex {
    let i = v / 6u;
    let corner = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u)[v % 6u];
    let xy = vec2<f32>(f32(corner & 1u), f32(corner >> 1u)) - vec2<f32>(0.5);
    let width = unpack2x16float(draw.widths)[layer] * 0.1;
    let centre = draw.world_from_local * centres[draw.centre_start + i];
    let world = centre + vec4<f32>((draw.right * xy.x + draw.up * xy.y) * width, 0.0);
    var clip = draw.clip_from_world * world;
    if depth_in_range(clip) {
        clip.z = biased_z(clip, world, layer == 1u);
    }
    return Vertex(clip, draw.rank_start + layer * draw.count + i + 1u);
}

@fragment
fn owner(v: Vertex) -> @location(0) u32 {
    return v.owner;
}
