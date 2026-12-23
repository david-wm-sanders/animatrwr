// Test-only centre rasteriser. All draws finish a phase before the next phase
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

fn inside_frustum(clip: vec4<f32>) -> bool {
    // Reject non-finite components before division or integer conversion.
    let exponent = bitcast<vec4<u32>>(clip) & vec4<u32>(0x7f800000u);
    return all(exponent != vec4<u32>(0x7f800000u)) && clip.w > 0.0
        && clip.z >= 0.0 && clip.z <= clip.w && all(abs(clip.xy) <= vec2<f32>(clip.w));
}

@compute @workgroup_size(128)
fn raster(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= draw.count { return; }
    let centre = draw.centre_start + i;
    let world = draw.world_from_local * centres[centre];
    var clip = draw.clip_from_world * world;
    if !inside_frustum(clip) { return; }
    let outline = thread.y == 1u;
    if outline && any(draw.outline_shift != vec3<f32>(0.0)) {
        // Match Classic's depth bias without moving the projected centre.
        let biased = draw.clip_from_world * (world + vec4<f32>(draw.outline_shift, 0.0));
        if biased.w > 0.0 {
            clip.z = clamp((biased.z / biased.w) * clip.w, 0.0, clip.z);
        }
    }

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
