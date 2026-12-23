// Stage 9A. A bit means that this owner has a main sample in the pixel,
// before wall rejection, boundary extraction or candidate truncation.
// The test scenes have at most five owners. These are not global IDs.
struct Grid {
    size: vec2<u32>,
    tiles: vec2<u32>,
}
@group(0) @binding(0) var<uniform> grid: Grid;
@group(0) @binding(1) var<storage, read> pixels: array<u32>;
@group(0) @binding(2) var<storage, read_write> sources: array<u32>;
@group(0) @binding(3) var<storage, read_write> expanded: array<u32>;
@group(0) @binding(4) var<storage, read_write> lists: array<u32>;
@group(0) @binding(5) var<storage, read_write> args: array<atomic<u32>>;
@group(0) @binding(6) var<storage, read_write> ping: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read_write> pong: array<vec2<u32>>;

var<workgroup> owners: atomic<u32>;

@compute @workgroup_size(8,8)
fn collect(@builtin(global_invocation_id) id: vec3<u32>,
           @builtin(workgroup_id) tile: vec3<u32>,
           @builtin(local_invocation_index) thread: u32) {
    if all(id.xy < grid.size) {
        let mask = pixels[id.y * grid.size.x + id.x];
        if mask != 0u { atomicOr(&owners, mask); }
    }
    workgroupBarrier();
    if thread == 0u {
        sources[tile.y * grid.tiles.x + tile.x] = atomicLoad(&owners);
    }
}

@compute @workgroup_size(8,8)
fn classify(@builtin(global_invocation_id) id: vec3<u32>,
            @builtin(workgroup_id) tile: vec3<u32>,
            @builtin(local_invocation_index) thread: u32) {
    // All seeds visiting any intermediate tile are within 16+8+4+2+1 px
    // of their original source. Four tiles also cover 16 px glow + filter.
    for (var i = thread; i < 81u; i += 64u) {
        let q = tile.xy + vec2<u32>(i % 9u, i / 9u) - 4u;
        if all(q < grid.tiles) {
            let mask = sources[q.y * grid.tiles.x + q.x];
            if mask != 0u { atomicOr(&owners, mask); }
        }
    }
    workgroupBarrier();
    let mask = atomicLoad(&owners);
    if thread == 0u {
        let index = tile.y * grid.tiles.x + tile.x;
        expanded[index] = mask;
        if mask != 0u {
            let bucket = min(countOneBits(mask), 2u) - 1u;
            let slot = atomicAdd(&args[3u * bucket], 1u);
            lists[bucket * grid.tiles.x * grid.tiles.y + slot] = index;
        }
    }
    // Neighbour reads can cross into skipped tiles in either buffer.
    // Restore both sentinels once so no jump can see a previous frame.
    if mask == 0u && all(id.xy < grid.size) {
        let base = (id.y * grid.size.x + id.x) * 4u;
        for (var lane = 0u; lane < 4u; lane++) {
            ping[base + lane] = vec2<u32>(0xffffffffu);
            pong[base + lane] = vec2<u32>(0xffffffffu);
        }
    }
}
