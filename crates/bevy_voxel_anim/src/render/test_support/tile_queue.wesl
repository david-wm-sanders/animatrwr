// D.5. Keep all decisions on the device between bounded append and the
// mixed hardware pass. Dispatch records occupy vec4s, with one padding word.
@group(0) @binding(0) var<storage, read> config: vec4<u32>; // columns, slots, spans, scan blocks
@group(0) @binding(1) var<storage, read> overflow: u32;
@group(0) @binding(2) var<storage, read> counts: array<u32>;
@group(0) @binding(3) var<storage, read> exact: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read> rejected: u32;
@group(0) @binding(5) var<storage, read_write> commands: array<vec4<u32>>;
@group(0) @binding(6) var<storage, read_write> headers: array<u32>;
@group(0) @binding(7) var<storage, read_write> mapping: array<vec4<u32>>;

@compute @workgroup_size(1)
fn retry() {
    // Match D.3 count, local scan, totals, offsets and scatter in order.
    let work = array<u32, 5>(config.z, config.w, 1u, config.w, config.z);
    for (var i = 0u; i < 5u; i++) {
        commands[i] = vec4<u32>(select(0u, work[i], overflow != 0u), 1u, 1u, 0u);
    }
}

// Batch width affects only the compact queue and resolve envelope.
// config.y still controls independent per-tile append capacity.
@if(WIDE_256) const WIDTH = 256u;
@if(WIDE_128) const WIDTH = 128u;
@if(WIDE_64) const WIDTH = 64u;
@if(!WIDE_256 && !WIDE_128 && !WIDE_64) const WIDTH = 32u;

var<workgroup> occupied: atomic<u32>;
var<workgroup> origins: array<vec2<u32>, WIDTH>;

@compute @workgroup_size(WIDTH)
fn compact_queue(@builtin(workgroup_id) group: vec3<u32>,
                 @builtin(num_workgroups) batches: vec3<u32>,
                 @builtin(local_invocation_index) lane: u32) {
    pack_tiles(group.x, batches.x, lane, WIDTH * group.x + lane, false);
}

// Mirrors CaptureGrid. Pad a short row with inactive lanes so a scissor
// never wraps into the next row. All lanes still participate in the barrier.
@compute @workgroup_size(WIDTH)
fn compact_rectangles(@builtin(workgroup_id) group: vec3<u32>,
                      @builtin(num_workgroups) batches: vec3<u32>,
                      @builtin(local_invocation_index) lane: u32) {
    let tile = rectangular_tile(group.x, lane, config.x);
    pack_tiles(group.x, batches.x, lane, tile, true);
}

fn rectangular_tile(batch: u32, lane: u32, columns: u32) -> u32 {
    let cols = min(columns, WIDTH);
    let rows = max(1u, WIDTH / columns);
    let across = (columns + cols - 1u) / cols;
    let x = (batch % across) * cols + lane % cols;
    let y = (batch / across) * rows + lane / cols;
    return select(0xffffffffu, y * columns + x, x < columns && lane < cols * rows);
}

// D.8D small-pane trial. Each tile needs only the union of mesh and cloud
// spans. A single workgroup builds the mapping and header for its rectangle.
// Element zero holds the grid width. All following spans are half-open.
@group(0) @binding(8) var<storage, read> spans: array<vec4<u32>>;

@compute @workgroup_size(WIDTH)
fn compact_occupancy(@builtin(workgroup_id) group: vec3<u32>,
                     @builtin(local_invocation_index) lane: u32) {
    let columns = spans[0].x;
    let tile = rectangular_tile(group.x, lane, columns);
    if tile < arrayLength(&mapping) {
        let xy = vec2<u32>(tile % columns, tile / columns);
        var address = vec4<u32>(0u);
        for (var i = 1u; i < arrayLength(&spans); i++) {
            let rect = spans[i];
            if all(xy >= rect.xy) && all(xy < rect.zw) {
                let slot = atomicAdd(&occupied, 1u);
                origins[slot] = 16u * xy;
                address = vec4<u32>(slot, 0u, 0u, group.x + 1u);
                break;
            }
        }
        mapping[tile] = address;
    }
    finish_batch(group.x, lane);
}

fn pack_tiles(batch: u32, batches: u32, lane: u32, tile: u32, rectangular: bool) {
    if tile < arrayLength(&counts) {
        var range = vec2<u32>(tile * config.y, counts[tile]);
        if overflow != 0u { range = exact[tile]; }
        if rejected != 0u { range.y = 0u; }
        if range.y != 0u {
            let slot = atomicAdd(&occupied, 1u);
            origins[slot] = 16u * vec2<u32>(tile % config.x, tile / config.x);
            mapping[tile] = vec4<u32>(slot, range.x, overflow, select(0u, batch + 1u, rectangular));
        } else if rectangular {
            mapping[tile] = vec4<u32>(0u);
        }
        commands[batches + tile] = vec4<u32>(3u, range.y, 3u * tile, 0u);
    }
    finish_batch(batch, lane);
}

fn finish_batch(batch: u32, lane: u32) {
    workgroupBarrier();
    let n = atomicLoad(&occupied);
    let first = (1u + 2u * WIDTH) * batch;
    if lane == 0u {
        headers[first] = 1024u * n;
        commands[batch] = vec4<u32>(2u, 2u, 4u * n, 0u);
    }
    // Direct dispatch pads to WIDTH slots. Preserve the shader's default
    // out-of-viewport check without wrapping on the final pixel.
    let xy = select(vec2<u32>(0x40000000u), origins[lane], lane < n);
    headers[first + 2u * lane + 1u] = xy.x;
    headers[first + 2u * lane + 2u] = xy.y;
}
