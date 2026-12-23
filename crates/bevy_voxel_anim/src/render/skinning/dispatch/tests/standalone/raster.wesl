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
}

struct Pixel {
    depth: atomic<u32>,
    owner: atomic<u32>,
    color: u32,
}

@group(0) @binding(0) var<uniform> draw: Draw;
@group(0) @binding(1) var<storage, read> centres: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> points: array<VoxelPoint8>;
@group(0) @binding(3) var<storage, read_write> pixels: array<Pixel>;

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
    let clip = draw.clip_from_world * world;
    if !inside_frustum(clip) { return; }

    // Top-left origin. Reject right/bottom edges, including rounding to size.
    let ndc = clip.xyz / clip.w;
    let screen = (ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5)) * vec2<f32>(draw.size);
    if !(all(screen >= vec2<f32>(0.0)) && all(screen < vec2<f32>(draw.size))) { return; }
    let pixel = u32(screen.y) * draw.size.x + u32(screen.x);
    // Positive float bits sort in reverse-Z order. Canonicalise negative zero.
    let depth = bitcast<u32>(ndc.z) & 0x7fffffffu;
    if draw.phase == 0u {
        atomicMax(&pixels[pixel].depth, depth);
        return;
    }

    // A posed centre identifies an instance and point even on a shared page.
    // Zero is background. Later centres provisionally win exact depth ties.
    let id = centre + 1u;
    if draw.phase == 1u {
        if depth == atomicLoad(&pixels[pixel].depth) {
            atomicMax(&pixels[pixel].owner, id);
        }
        return;
    }

    if id == atomicLoad(&pixels[pixel].owner) {
        let point = points[draw.point_start + i];
        var color = point.packed_color;
        if use_bone_color(draw.flags) {
            color = pack4x8unorm(constraint_color(voxel_bone(point)));
        }
        pixels[pixel].color = color;
    }
}
