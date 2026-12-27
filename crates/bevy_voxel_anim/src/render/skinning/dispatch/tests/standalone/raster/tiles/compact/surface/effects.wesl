// Stage 5. One isolated cloud per input. The winner ID covers both layers,
// but alpha follows the original point, including its unbiased centre.
import bevy_voxel_anim::shaders::raster::footprint::{draw, centres, square_at};
import bevy_voxel_anim::shaders::raster::candidate::{points, Candidate, colour_square, posed, point_colour};
import bevy_voxel_anim::shaders::formats::voxel8::voxel_position;
import bevy_voxel_anim::shaders::common::colour::linear_rgba8;

@group(0) @binding(3) var<storage, read_write> records: array<Candidate>;

// Stage 6B.5. Only active characters bind (edge, band) in posed model units.
@if(POINT_EFFECTS)
@group(0) @binding(15) var<uniform> sweep: vec2<f32>;

@if(POINT_EFFECTS)
fn point_opacity(height: f32) -> f32 {
    return smoothstep(0.0, sweep.y, sweep.x - height);
}

@if(POINT_EFFECTS)
fn faded_rgba8(colour: u32, factor: f32) -> u32 {
    // Keep straight RGB and the layer's own alpha. Only alpha needs rounding.
    let alpha = u32(round(f32(colour >> 24u) * factor));
    return (colour & 0x00ffffffu) | (alpha << 24u);
}

// A single lane holds both Classic footprints. The earlier Stage 5 probe
// still supplies a staged frame and dispatches one lane per layer.
@compute @workgroup_size(128)
fn project_fused(@builtin(global_invocation_id) thread: vec3<u32>) {
    if thread.x >= draw.count { return; }
    let centre = posed(thread.x);
    let world = draw.world_from_local * centre;
    @if(POINT_EFFECTS) let factor = point_opacity(centre.y);
    @if(FUSED) let end = draw.centre_start_or_layers;
    @if(!FUSED) let end = thread.y + 1u;
    for (var layer = thread.y; layer < end; layer++) {
        let b = square_at(world, layer);
        let id = draw.rank_start + layer * draw.count + thread.x;
        var candidate = colour_square(thread.x, layer, b);
        // Even a fully faded point must occlude deeper points of this cloud.
        @if(POINT_EFFECTS) { candidate.color = faded_rgba8(candidate.color, factor); }
        records[id] = candidate;
    }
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
    @if(!FUSED) let centre = centres[draw.centre_start_or_layers + point];
    // For these perspective cameras clip.w is positive forward distance.
    let clip = draw.clip_from_world * (draw.world_from_local * centre);
    hits[i] = Hit(bitcast<f32>(key.y), colors[i], centre.y, clip.w);
}

// Tile shading has already selected the straight RGBA8 for each winner.
// No point, pose or effect lookup is needed here, even during a sweep.
@compute @workgroup_size(128)
fn collect_projected(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= arrayLength(&keys) { return; }
    hits[i] = Hit(bitcast<f32>(keys[i].y), colors[i], 0.0, 0.0);
}

// Solid, uniform-opacity and per-character capsule fades share this path.
// Preserve bind height for effects that do not follow the animated pose.
// The isolated cloud's ranks start at one. Layer one is the outline.
@compute @workgroup_size(128)
fn collect_static(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= arrayLength(&keys) { return; }
    let key = keys[i];
    if key.x == 0u { hits[i] = Hit(); return; }
    let rank = key.x - 1u;
    let point = rank % draw.count;
    let height = voxel_position(points[draw.point_start + point]).y;
    hits[i] = Hit(bitcast<f32>(key.y), point_colour(point, rank / draw.count), height, 0.0);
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

// Stage 6C verification bridge. Translate only after the layer-major tie
// break. Each draw owns a separate surface, so the owner is model-local.
// Like Plan 35, depth zero is valid and a negative depth means empty.
struct DepthOwner {
    depth: f32,
    owner: u32,
}

@group(0) @binding(16) var<storage, read_write> winners: array<DepthOwner>;

@if(SCENE_DEPTH) @group(0) @binding(17) var<storage, read> scene_depth: array<u32>;

@compute @workgroup_size(128)
fn pack_surface(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= arrayLength(&keys) { return; }
    let key = keys[i];
    // Reverse Z. If the closest cloud sample fails, all interior points
    // fail as well. Keep exact ties in both the control and early paths.
    @if(SCENE_DEPTH) {
        if key.y < scene_depth[i] { winners[i] = DepthOwner(-1.0, 0u); return; }
    }
    if key.x == 0u { winners[i] = DepthOwner(-1.0, 0u); return; }
    let rank = key.x - 1u;
    let owner = 1u + 2u * (rank % draw.count) + rank / draw.count;
    winners[i] = DepthOwner(bitcast<f32>(key.y), owner);
}

// Expand for the existing compositor and compare with its original Hit.
// Resolve colour from this draw's candidates independently of colors[i].
@compute @workgroup_size(128)
fn unpack_surface(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= arrayLength(&winners) { return; }
    let hit = winners[i];
    if hit.depth < 0.0 || hit.owner == 0u { hits[i] = Hit(); return; }
    let point = (hit.owner - 1u) >> 1u;
    let layer = (hit.owner - 1u) & 1u;
    let colour = records[layer * draw.count + point].color;
    @if(FUSED) hits[i] = Hit(hit.depth, colour, 0.0, 0.0);
    @if(!FUSED) {
        let centre = centres[draw.centre_start_or_layers + point];
        let clip = draw.clip_from_world * (draw.world_from_local * centre);
        hits[i] = Hit(hit.depth, colour, centre.y, clip.w);
    }
}
