// Test-only centre and billboard rasterisers. All draws finish a phase before the next phase
// starts, so depth, owner and colour can never come from different points.
import bevy_animated_pointclouds::shaders::raster::footprint::{draw, centres, depth_in_range, biased_z, project_square, sample_xy, square_at, Square};
import bevy_animated_pointclouds::shaders::raster::candidate::{point_colour, posed};

// Least-significant word first so both paths share clearing and resolve.
// The packed pass needs only storage atomicMax, never a 64-bit atomic load.
struct Winner {
    owner: atomic<u32>,
    depth: atomic<u32>,
}

@if(PACKED)
@group(0) @binding(3) var<storage, read_write> keys: array<atomic<u64>>;
@if(!PACKED)
@group(0) @binding(3) var<storage, read_write> winners: array<Winner>;
@if(!PACKED)
@group(0) @binding(4) var<storage, read_write> colors: array<u32>;

@compute @workgroup_size(128)
fn raster(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i >= draw.count { return; }
    let centre = draw.centre_start_or_layers + i;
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
                    colors[pixel] = point_colour(i, u32(outline));
                }
            }
            // Profiling control: project each point but avoid competing writes.
            default: { colors[rank - 1u] = depth ^ pixel; }
        }
    }
}

@compute @workgroup_size(128)
fn billboards(@builtin(global_invocation_id) thread: vec3<u32>) {
    // Resolve by winning rank instead of projecting all points a third time.
    // A batch writes only its own samples, including equal-depth ties.
    @if(FUSED && !PACKED) {
        if draw.phase == 2u {
            if thread.x >= draw.size.x { return; }
            let first = (thread.y * draw.size.x + thread.x) * draw.samples;
            for (var lane = 0u; lane < draw.samples; lane++) {
                let j = first + lane;
                let rank = atomicLoad(&winners[j].owner);
                if rank <= draw.rank_start { continue; }
                let local = rank - draw.rank_start - 1u;
                let layer = local / draw.count;
                if layer < draw.centre_start_or_layers {
                    colors[j] = point_colour(local % draw.count, layer);
                }
            }
            return;
        }
    }
    let i = thread.x;
    if i >= draw.count { return; }
    @if(FUSED) {
        let world = draw.world_from_local * posed(i);
        for (var layer = 0u; layer < draw.centre_start_or_layers; layer++) {
            cover(i, layer, square_at(world, layer));
        }
    }
    @if(!FUSED) { cover(i, thread.y, project_square(i, thread.y)); }
}

fn cover(i: u32, layer: u32, b: Square) {
    if any(b.hi <= b.lo) { return; }
    let outline = layer == 1u;
    let rank = draw.rank_start + layer * draw.count + i + 1u;
    let end = (b.hi + vec2<u32>(255u)) / 256u;
    for (var y = b.lo.y / 256u; y < end.y; y++) {
        for (var x = b.lo.x / 256u; x < end.x; x++) {
            let first = (y * draw.size.x + x) * draw.samples;
            for (var lane = 0u; lane < draw.samples; lane++) {
                let p = sample_xy(vec2<u32>(x, y), lane);
                if all(p >= b.lo) && all(p < b.hi) {
                    compete(first + lane, b.depth, rank, i, outline);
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
    let centre = draw.world_from_local * centres[draw.centre_start_or_layers + i];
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
