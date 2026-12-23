// A bin has one bit for every ordered point/layer in this test scene.
// The dense mask bounds the worst case even when every square covers a tile.
import bevy_voxel_anim::trial::footprint::{draw, project_square, sample_xy};
import bevy_voxel_anim::shaders::formats::voxel8::{VoxelPoint8, voxel_bone};
import bevy_voxel_anim::shaders::common::colour::{constraint_color, use_bone_color};

const TILE = 8u;

struct Candidate {
    lo: vec2<u32>,
    hi: vec2<u32>,
    depth: u32,
    color: u32,
}

@group(0) @binding(2) var<storage, read> points: array<VoxelPoint8>;
@group(0) @binding(3) var<storage, read_write> bins: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read_write> records: array<Candidate>;

fn bin_base(tile: vec2<u32>, count: u32) -> u32 {
    let columns = (draw.size.x + TILE - 1u) / TILE;
    return (tile.y * columns + tile.x) * ((count + 31u) / 32u);
}

// One invocation per point per layer. Project once and initialise only
// records with covered bounds. Clearing the masks retires stale records.
@compute @workgroup_size(128)
fn bin_points(@builtin(global_invocation_id) thread: vec3<u32>) {
    if thread.x >= draw.count { return; }
    let b = project_square(thread.x, thread.y);
    if any(b.hi <= b.lo) { return; }
    let id = draw.rank_start + thread.y * draw.count + thread.x;
    let point = points[draw.point_start + thread.x];
    var color = point.packed_color;
    if use_bone_color(draw.flags) {
        color = pack4x8unorm(constraint_color(voxel_bone(point)));
    }
    records[id] = Candidate(b.lo, b.hi, b.depth, select(color, draw.outline_color, thread.y == 1u));

    let start = b.lo / (256u * TILE);
    let last = (b.hi - vec2<u32>(1u)) / (256u * TILE);
    for (var y = start.y; y <= last.y; y++) {
        for (var x = start.x; x <= last.x; x++) {
            let base = bin_base(vec2<u32>(x, y), arrayLength(&records));
            atomicOr(&bins[base + id / 32u], 1u << (id % 32u));
        }
    }
}

// A pass boundary makes every bin visible. Read the same two buffers as
// ordinary storage here. Each invocation owns exactly one output sample.
@group(0) @binding(8) var<storage, read> masks: array<u32>;
@group(0) @binding(5) var<storage, read> candidates: array<Candidate>;
@group(0) @binding(6) var<storage, read_write> keys: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read_write> colors: array<u32>;

@compute @workgroup_size(8, 8)
fn shade_tiles(@builtin(global_invocation_id) thread: vec3<u32>) {
    if any(thread.xy >= draw.size) { return; }
    let p = sample_xy(thread.xy, thread.z);
    let base = bin_base(thread.xy / TILE, arrayLength(&candidates));
    let words = (arrayLength(&candidates) + 31u) / 32u;
    var key = vec2<u32>(0u);
    var color = 0u;
    for (var j = 0u; j < words; j++) {
        var bits = masks[base + j];
        // Consume low bits first. Ascending rank plus >= reproduces the
        // hardware tie rule regardless of insertion order or atomic races.
        while bits != 0u {
            let id = j * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            let b = candidates[id];
            if b.depth >= key.y && all(p >= b.lo) && all(p < b.hi) {
                key = vec2<u32>(id + 1u, b.depth);
                color = b.color;
            }
        }
    }
    // Write background as well, avoiding a separate output clear.
    let index = (thread.y * draw.size.x + thread.x) * draw.samples + thread.z;
    keys[index] = key;
    colors[index] = color;
}
