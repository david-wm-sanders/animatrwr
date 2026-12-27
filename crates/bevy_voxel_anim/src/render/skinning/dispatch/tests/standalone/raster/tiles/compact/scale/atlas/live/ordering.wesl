// Plan 25, 8D.5. One group per actor tile, after normal scatter.
// Only rank references move. Packed shading still reads the same depth
// bits and uses the original point rank to break ties inside any bucket.
import bevy_voxel_anim::shaders::raster::compact::{records, tile_header, ids, rejected};

@group(0) @binding(18) var<storage, read_write> output: array<u32>;

// Isolate the extra dispatch and list traffic without changing locality.
@compute @workgroup_size(64)
fn copy_list(@builtin(workgroup_id) group: vec3<u32>,
             @builtin(local_invocation_index) lane: u32) {
    let h = tile_header(group.x);
    if rejected != 0u { return; }
    for (var i = lane; i < h.count; i += 64u) {
        output[h.offset + i] = ids[h.offset + i];
    }
}

var<workgroup> maxima: array<atomic<u32>, 4>;

// Cheaper control. Leave the original list in place. Save the nearest
// depth at the start of each of up to four contiguous runs. Only the
// untimed replay consumes these bounds, so no skipping affects timings.
@compute @workgroup_size(64)
fn batch_bounds(@builtin(workgroup_id) group: vec3<u32>,
                @builtin(local_invocation_index) lane: u32) {
    let h = tile_header(group.x);
    let n = select(0u, h.count, rejected == 0u);
    let span = max(64u, (n + 3u) / 4u);
    for (var i = lane; i < n; i += 64u) {
        atomicMax(&maxima[i / span], records[ids[h.offset + i]].depth);
    }
    workgroupBarrier();
    if lane < 4u && lane * span < n {
        output[h.offset + lane * span] = atomicLoad(&maxima[lane]);
    }
}

var<workgroup> nearest: atomic<u32>;
var<workgroup> inverted_far: atomic<u32>;
var<workgroup> sizes: array<atomic<u32>, 4>;
var<workgroup> cursors: array<atomic<u32>, 4>;

// Positive reverse-Z float bits sort as unsigned integers. Complement
// the far key so zero-initialised shared memory works for both extrema.
@compute @workgroup_size(64)
fn near_first(@builtin(workgroup_id) group: vec3<u32>,
              @builtin(local_invocation_index) lane: u32) {
    let h = tile_header(group.x);
    let n = select(0u, h.count, rejected == 0u);
    var high = 0u;
    var low = 0u;
    for (var i = lane; i < n; i += 64u) {
        let z = records[ids[h.offset + i]].depth;
        high = max(high, z);
        low = max(low, ~z);
    }
    if lane < n {
        atomicMax(&nearest, high);
        atomicMax(&inverted_far, low);
    }
    workgroupBarrier();
    let first = atomicLoad(&nearest);
    let width = (first - (~atomicLoad(&inverted_far))) / 4u + 1u;
    for (var i = lane; i < n; i += 64u) {
        let bucket = (first - records[ids[h.offset + i]].depth) / width;
        atomicAdd(&sizes[bucket], 1u);
    }
    workgroupBarrier();
    let second = atomicLoad(&sizes[0]);
    let third = second + atomicLoad(&sizes[1]);
    let starts = vec4<u32>(0u, second, third, third + atomicLoad(&sizes[2]));
    for (var i = lane; i < n; i += 64u) {
        let rank = ids[h.offset + i];
        let bucket = (first - records[rank].depth) / width;
        let slot = starts[bucket] + atomicAdd(&cursors[bucket], 1u);
        output[h.offset + slot] = rank;
    }
}
