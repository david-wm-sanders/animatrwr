// Stage 8B.2 verification only. Read both actors directly from retained
// tiles. The two bindings can refer to the same page. No projected
// scratch survives here, so fetch the original point colour by local ID.
import bevy_voxel_anim::shaders::raster::atlas::Region;
import bevy_voxel_anim::shaders::raster::compact::TILE;
import bevy_voxel_anim::shaders::raster::candidate::points;
import bevy_voxel_anim::trial::effects::Hit;

struct Pair {
    size: vec2<u32>,
    rows: vec2<u32>,
    starts: vec2<u32>,
    outline: u32,
    padding: u32,
}

// Verification bridge to the unmodified Stage 7 pair compositor.
// The dense hits are never part of the retained page layout.
@group(0) @binding(8) var<storage, read_write> left_hits: array<Hit>;
@group(0) @binding(9) var<storage, read_write> right_hits: array<Hit>;
@group(0) @binding(18) var<uniform> pair: Pair;
@group(0) @binding(19) var<storage, read> left_dir: array<Region>;
@group(0) @binding(20) var<storage, read> left_keys: array<vec2<u32>>;
@group(0) @binding(21) var<storage, read> right_dir: array<Region>;
@group(0) @binding(22) var<storage, read> right_keys: array<vec2<u32>>;
// Write-only evidence for the CPU comparison. Composition never reads it.
@group(0) @binding(23) var<storage, read_write> audit: array<vec2<u32>>;

fn lookup(slot: u32, xy: vec2<u32>, lane: u32) -> vec2<u32> {
    let empty = vec2<u32>(bitcast<u32>(-1.0), 0u);
    let row = pair.rows[slot];
    if row == 0xffffffffu { return empty; }
    var region: Region;
    if slot == 0u { region = left_dir[row]; }
    else { region = right_dir[row]; }
    let local = xy / TILE - region.origin;
    if any(local >= region.extent) { return empty; }
    let tile = region.base + local.y * region.extent.x + local.x;
    let offset = xy % TILE;
    let index = ((tile * TILE + offset.y) * TILE + offset.x) * 4u + lane;
    if slot == 0u { return left_keys[index]; }
    return right_keys[index];
}

fn surface_hit(key: vec2<u32>, start: u32) -> Hit {
    if key.y == 0u { return Hit(); }
    let owner = key.y - 1u;
    let rgba = points[start + (owner >> 1u)].packed_color;
    let colour = select(rgba, pair.outline, (owner & 1u) != 0u);
    return Hit(bitcast<f32>(key.x), colour, 0.0, 0.0);
}

@compute @workgroup_size(8, 8)
fn gather_tiles(@builtin(global_invocation_id) thread: vec3<u32>) {
    if any(thread.xy >= pair.size) { return; }
    let pixel = thread.y * pair.size.x + thread.x;
    for (var lane = 0u; lane < 4u; lane++) {
        let ka = lookup(0u, thread.xy, lane);
        let kb = lookup(1u, thread.xy, lane);
        let i = pixel * 4u + lane;
        audit[i] = ka;
        audit[arrayLength(&left_hits) + i] = kb;
        left_hits[i] = surface_hit(ka, pair.starts.x);
        right_hits[i] = surface_hit(kb, pair.starts.y);
    }
}
