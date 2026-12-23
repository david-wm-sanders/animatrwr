// Stage 5. One isolated cloud per input. The winner ID covers both layers,
// but alpha follows the original point, including its unbiased centre.
import bevy_voxel_anim::trial::footprint::{draw, centres, square_at};
import bevy_voxel_anim::trial::candidate::{points, Candidate, colour_square};
import bevy_voxel_anim::shaders::animation::skinning::skin_position;
import bevy_voxel_anim::shaders::formats::voxel8::{voxel_position, voxel_bone};
import bevy_voxel_anim::shaders::common::colour::linear_rgba8;

@group(0) @binding(3) var<storage, read_write> records: array<Candidate>;
@group(0) @binding(4) var<storage, read> poses: array<mat4x4<f32>>;

fn posed(i: u32) -> vec4<f32> {
    let p = points[draw.point_start + i];
    return skin_position(voxel_position(p), poses[voxel_bone(p)]);
}

// Small parity probe. No posed centre binding in this entry point.
@compute @workgroup_size(128)
fn project_fused(@builtin(global_invocation_id) thread: vec3<u32>) {
    if thread.x >= draw.count { return; }
    let world = draw.world_from_local * posed(thread.x);
    let b = square_at(world, thread.y);
    let id = draw.rank_start + thread.y * draw.count + thread.x;
    records[id] = colour_square(thread.x, thread.y, b);
}

struct Hit {
    depth: f32,
    rgba: u32,
    height: f32,
    distance: f32,
}

@group(0) @binding(5) var<storage, read> keys: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read> colors: array<u32>;
@group(0) @binding(7) var<storage, read_write> hits: array<Hit>;

@compute @workgroup_size(128)
fn collect(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= arrayLength(&keys) { return; }
    let key = keys[i];
    if key.x == 0u { hits[i] = Hit(); return; }
    let point = (key.x - 1u) % draw.count;
    @if(FUSED) let centre = posed(point);
    @if(!FUSED) let centre = centres[draw.centre_start + point];
    // For these perspective cameras clip.w is positive forward distance.
    let clip = draw.clip_from_world * (draw.world_from_local * centre);
    hits[i] = Hit(bitcast<f32>(key.y), colors[i], centre.y, clip.w);
}

struct Effect {
    opacity: f32,
    edge: f32,
    band: f32,
    near_fade: f32,
}

@group(0) @binding(8) var<storage, read> a: array<Hit>;
@group(0) @binding(9) var<storage, read> b: array<Hit>;
@group(0) @binding(10) var<uniform> effects: array<Effect, 2>;
@group(0) @binding(11) var<storage, read_write> output: array<vec4<f32>>;

fn shade(hit: Hit, fx: Effect) -> vec4<f32> {
    let colour = linear_rgba8(hit.rgba);
    var alpha = colour.a * fx.opacity;
    if fx.band > 0.0 { alpha *= smoothstep(0.0, fx.band, fx.edge - hit.height); }
    if fx.near_fade > 0.0 { alpha *= smoothstep(2.0, 8.0, hit.distance); }
    return vec4<f32>(colour.rgb * alpha, alpha);
}

// A later draw wins ties. Blend linear premultiplied colour per sample,
// then resolve. The transparent clear contributes no light.
@compute @workgroup_size(128)
fn resolve_pair(@builtin(global_invocation_id) thread: vec3<u32>) {
    let pixel = thread.x;
    if pixel >= arrayLength(&output) { return; }
    var sum = vec4<f32>(0.0);
    for (var lane = 0u; lane < 4u; lane++) {
        let i = pixel * 4u + lane;
        let x = shade(a[i], effects[0]);
        let y = shade(b[i], effects[1]);
        let first = a[i].depth > b[i].depth;
        let front = select(y, x, first);
        let back = select(x, y, first);
        sum += front + (1.0 - front.a) * back;
    }
    output[pixel] = sum * 0.25;
}
