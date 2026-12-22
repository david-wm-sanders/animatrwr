// Full-view experiment. Append the directory to the mesh heads buffer so
// the resolve still fits eight storage bindings. Word offsets:
//   attempts | one or four heads per pixel | masks | active count | active tile IDs
// The direct path ends after masks. Only the list path appends IDs.
// Rasterisation or a scan of the sample heads supplies bit 31. Add cloud bits
// after the gather, using only the original draws binned to this tile.
const MESH_TILE = 0x80000000u;
@group(0) @binding(5) var<storage, read_write> building: array<atomic<u32>>;

fn mask_start(size: vec2u) -> u32 {
    return 1u + size.x * size.y * HEADS_PER_PIXEL;
}

fn grid_size(size: vec2u) -> vec2u {
    return (size + STORAGE_SIDE - 1u) / STORAGE_SIDE;
}

fn publish_mask(coord: vec2u, size: vec2u, mesh: u32, append: bool) {
    let grid = grid_size(size);
    let tile = coord.y * grid.x + coord.x;
    let offset = mask_start(size);
    let counter = offset + grid.x * grid.y;
    var mask = mesh;
    for (var i = directory[tile]; i < directory[tile + 1u]; i++) {
        let draw = directory[i];
        // Nonempty slots include outlines. Opaque depth can still reject
        // individual cloud samples during the exact resolve.
        if slots[tile_entry(rects[draw], coord)] != END {
            mask |= 1u << draw;
        }
    }
    if mask != 0u {
        atomicStore(&building[offset + tile], mask);
        if !append { return; }
        let index = atomicAdd(&building[counter], 1u);
        atomicStore(&building[counter + 1u + index], tile);
    }
}

fn build_mask(id: vec3u, append: bool) {
    let size = textureDimensions(scene);
    let grid = grid_size(size);
    if any(id.xy >= grid) { return; }
    let tile = id.y * grid.x + id.x;
    let mesh = atomicLoad(&building[mask_start(size) + tile]);
    publish_mask(id.xy, size, mesh, append);
}

// Both scans reuse dense mesh capture. Word zero counts attempted nodes.
// Each subsequent head is a one-based link, so zero means no mesh sample.
// A: one invocation per tile. Walk contiguous rows until the first hit.
fn scan_rows(origin: vec2u, size: vec2u) -> u32 {
    let limit = min(origin + STORAGE_SIDE, size);
    for (var y = origin.y; y < limit.y; y++) {
        let row = 1u + y * size.x * LANES;
        for (var i = row + origin.x * LANES; i < row + limit.x * LANES; i++) {
            if atomicLoad(&building[i]) != 0u { return MESH_TILE; }
        }
    }
    return 0u;
}

@compute @workgroup_size(8, 8)
fn scan_serial(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(scene);
    let grid = grid_size(size);
    if any(id.xy >= grid) { return; }
    publish_mask(id.xy, size, scan_rows(id.xy * STORAGE_SIDE, size), false);
}

// B: one 8 x 8 workgroup per tile. Each pixel votes once in zero-initialised
// workgroup memory. Even out-of-bounds threads must reach the barrier.
var<workgroup> mesh_vote: atomic<u32>;

@compute @workgroup_size(8, 8)
fn scan_parallel(@builtin(workgroup_id) group: vec3u,
                 @builtin(global_invocation_id) id: vec3u,
                 @builtin(local_invocation_index) local: u32) {
    let size = textureDimensions(scene);
    if all(id.xy < size) {
        let first = 1u + (id.y * size.x + id.x) * HEADS_PER_PIXEL;
        var links = 0u;
        for (var lane = 0u; lane < HEADS_PER_PIXEL; lane++) {
            links |= atomicLoad(&building[first + lane]);
        }
        if links != 0u { atomicStore(&mesh_vote, MESH_TILE); }
    }
    workgroupBarrier();
    if local == 0u {
        publish_mask(group.xy, size, atomicLoad(&mesh_vote), false);
    }
}

@compute @workgroup_size(8, 8)
fn build_tiles(@builtin(global_invocation_id) id: vec3u) {
    build_mask(id, true);
}

@compute @workgroup_size(8, 8)
fn build_masks(@builtin(global_invocation_id) id: vec3u) {
    build_mask(id, false);
}

// Count -> prefix -> scatter. Each thread scans four lanes in registers,
// then the workgroup scans 64 pixel totals. Reserve one contiguous span
// per nonempty tile. Word zero still counts every attempted mesh node.
// Layout: attempts | 256 cursors per tile | masks | exclusive tile ends.
var<workgroup> sums: array<u32, 64>;
var<workgroup> tile_base: u32;

@compute @workgroup_size(8, 8)
fn prefix_tiles(@builtin(workgroup_id) group: vec3u,
                @builtin(local_invocation_index) i: u32) {
    let size = textureDimensions(scene);
    let grid = grid_size(size);
    let tile = group.y * grid.x + group.x;
    let first = 1u + tile * 256u + i * 4u;
    let x = atomicLoad(&building[first]);
    let y = x + atomicLoad(&building[first + 1u]);
    let z = y + atomicLoad(&building[first + 2u]);
    let w = z + atomicLoad(&building[first + 3u]);
    sums[i] = w;
    workgroupBarrier();

    // Finish every read before updating this round's inclusive sums.
    for (var step = 1u; step < 64u; step *= 2u) {
        var add = 0u;
        if i >= step { add = sums[i - step]; }
        workgroupBarrier();
        sums[i] += add;
        workgroupBarrier();
    }
    let total = sums[63];
    if i == 0u {
        if total != 0u {
            tile_base = atomicAdd(&building[0], total);
            atomicStore(&building[mask_start(size) + grid.x * grid.y + tile], tile_base + total);
        }
        publish_mask(group.xy, size, select(0u, MESH_TILE, total != 0u), false);
    }
    workgroupBarrier();
    if total == 0u { return; }

    let base = tile_base + sums[i] - w;
    atomicStore(&building[first], base + x);
    atomicStore(&building[first + 1u], base + y);
    atomicStore(&building[first + 2u], base + z);
    atomicStore(&building[first + 3u], base + w);
}

// One workgroup per screen tile per MSAA lane. All threads see the same
// mask. On overflow write the rejection sentinel even in empty tiles.
@compute @workgroup_size(8, 8)
fn resolve_direct(@builtin(workgroup_id) group: vec3u,
                  @builtin(global_invocation_id) id: vec3u) {
    let tile = group.y * grid_size(region.size).x + group.x;
    let mask = heads[mask_start(region.size) + tile];
    let valid = inputs_fit();
    if valid && mask == 0u { return; }
    if any(id.xy >= region.size) { return; }
    write_mixed(id, mask, valid);
}

// A fixed number of direct workgroups walks the GPU-built list. A list
// index has no bearing on the pixel address or the stable draw order.
@compute @workgroup_size(8, 8)
fn resolve_tiles(@builtin(workgroup_id) group: vec3u,
                 @builtin(local_invocation_id) local: vec3u,
                 @builtin(num_workgroups) groups: vec3u) {
    let grid = grid_size(region.size);
    let offset = mask_start(region.size);
    let total = grid.x * grid.y;
    let counter = offset + total;
    let valid = inputs_fit() && heads[counter] <= total;
    // Reject the entire frame on overflow, including otherwise skipped tiles.
    let count = select(total, heads[counter], valid);
    for (var i = group.x; i < count; i += groups.x) {
        var tile = i;
        if valid { tile = heads[counter + 1u + i]; }
        let xy = vec2u(tile % grid.x, tile / grid.x) * STORAGE_SIDE + local.xy;
        if any(xy >= region.size) { continue; }
        write_mixed(vec3u(xy, group.z), heads[offset + tile], valid);
    }
}
