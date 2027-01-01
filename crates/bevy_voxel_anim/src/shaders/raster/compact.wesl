// Flat bins for the isolated raster experiment. A record retains its original
// zero-based rank, even when clipped. Only scatter order is nondeterministic.
import bevy_voxel_anim::shaders::raster::footprint::{Draw, draw, sample_xy};
import bevy_voxel_anim::shaders::raster::candidate::{Candidate, project_candidate};
import bevy_voxel_anim::shaders::raster::footprint::square_at;

// The static projector reads a 16-byte local position and linear RGBA8.
// Both projectors hand identical records to the regional tile lists.
@if(STATIC_POINTS)
struct PositionColour {
    position: vec3<f32>,
    colour: u32,
}
@if(STATIC_POINTS)
@group(0) @binding(2) var<storage, read> static_points: array<PositionColour>;

@if(STATIC_POINTS)
fn project_static(i: u32) -> Candidate {
    let p = static_points[draw.point_start + i];
    let b = square_at(draw.world_from_local * vec4<f32>(p.position, 1.0), 0u);
    return Candidate(b.lo, b.hi, b.depth, p.colour);
}

const TILE = 8u;
const BLOCK = 256u;

struct Header {
    offset: u32,
    count: u32,
}
@group(0) @binding(3) var<storage, read_write> records: array<Candidate>;
@group(0) @binding(11) var<storage, read> rejected: u32;
// Count first, then reset in the local scan and reuse as scatter cursors.
@group(0) @binding(4) var<storage, read_write> cursors: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read_write> headers: array<Header>;
@group(0) @binding(6) var<storage, read_write> sums: array<u32>;
// 0 = ready, 1 = sum overflow, 2 = insufficient list capacity.
@group(0) @binding(7) var<storage, read_write> failed: atomic<u32>;
@group(0) @binding(8) var<storage, read_write> ids: array<u32>;
// The 6D storage isolation writes the final surface directly. Other
// trials retain the diagnostic rank/depth and separate sample colour.
@if(!WIDE)
@group(0) @binding(9) var<storage, read_write> keys: array<vec2<u32>>;
@if(WIDE)
@group(0) @binding(9) var<storage, read_write> hits: array<vec4<u32>>;
@group(0) @binding(10) var<storage, read_write> colors: array<u32>;

// Stage 7A keeps the original rank ranges. The caller clears unused
// ranges before binning. In this variant phase is the absolute view bit
// (the shared skinning union is the first row of the same mask).
@if(CULL)
@group(0) @binding(15) var<storage, read> visibility: array<u32>;

// A rectangular batch selects one actor per Z slice. Mixed batches can
// instead assign each workgroup a packed row and local point offset.
// Both layouts share clipping, point addressing and output ranks.
@if(DRAW_TABLE)
@group(0) @binding(0) var<storage, read> draws: array<Draw>;
@if(DRAW_TABLE && !POINT_RANGES)
@group(0) @binding(16) var<uniform> first_row: u32;
@if(POINT_RANGES)
// Binding 16 belongs to the region directory when projection also counts.
@group(0) @binding(19) var<storage, read> ranges: array<vec2<u32>>;

@if(POINT_RANGES)
fn select_range(group: u32, lane: u32) -> u32 {
    let job = ranges[group];
    draw = draws[job.x];
    return job.y + lane;
}

// One dense rank space spans the opaque camera. Retain the style owner
// and palette-resolved colour together for the post-visibility contour.
@if(VIEW_BATCH) @group(0) @binding(20) var<storage, read_write> sources: array<vec2<u32>>;

@compute @workgroup_size(128)
fn project(@builtin(global_invocation_id) thread: vec3<u32>,
           @builtin(workgroup_id) group: vec3<u32>,
           @if(VIEW_BATCH) @builtin(num_workgroups) grid: vec3<u32>,
           @builtin(local_invocation_index) lane: u32) {
    var point = thread.x;
    @if(DRAW_TABLE && !POINT_RANGES)
    draw = draws[first_row + thread.z];
    // The integrated camera projects only the main layer. Y continues
    // the range list here, but still selects a layer in other variants.
    @if(VIEW_BATCH) let layer = 0u;
    @if(!VIEW_BATCH) let layer = thread.y;
    @if(VIEW_BATCH) let range_id = group.y * grid.x + group.x;
    @if(!VIEW_BATCH) let range_id = group.x;
    @if(POINT_RANGES) {
        if range_id >= arrayLength(&ranges) { return; }
        point = select_range(range_id, lane);
    }
    if point >= draw.count { return; }
    @if(CULL)
    if (visibility[draw.phase >> 5u] & (1u << (draw.phase & 31u))) == 0u { return; }
    let id = draw.rank_start + layer * draw.count + point;
    @if(STATIC_POINTS) let candidate = project_static(point);
    @if(!STATIC_POINTS) let candidate = project_candidate(point, layer);
    records[id] = candidate;
    @if(VIEW_BATCH) sources[id] = vec2<u32>(ranges[range_id].x, candidate.color);
}

fn tile_id(tile: vec2<u32>, side: u32) -> u32 {
    return tile.y * ((draw.size.x + side - 1u) / side) + tile.x;
}

// Identical bounds on both visits. One rank can touch a tile only once,
// so the per-tile count is bounded by the checked record count.
fn visit(id: u32, scatter: bool, side: u32) {
    if id >= arrayLength(&records) { return; }
    let b = records[id];
    if any(b.hi <= b.lo) { return; }
    let start = b.lo / (256u * side);
    let last = (b.hi - vec2<u32>(1u)) / (256u * side);
    for (var y = start.y; y <= last.y; y++) {
        for (var x = start.x; x <= last.x; x++) {
            let tile = tile_id(vec2<u32>(x, y), side);
            let slot = atomicAdd(&cursors[tile], 1u);
            if scatter { ids[headers[tile].offset + slot] = id; }
        }
    }
}

@compute @workgroup_size(128)
fn count_tiles(@builtin(global_invocation_id) thread: vec3<u32>) {
    visit(thread.x, false, TILE);
}

fn checked_sum(a: u32, b: u32) -> u32 {
    let sum = a + b;
    if sum < a { atomicStore(&failed, 1u); }
    return sum;
}

var<workgroup> prefix: array<u32, BLOCK>;

// 4E. The totals pass leaves an exclusive base for each block. For
// block-relative lists, add it once before walking the tile's IDs.
fn tile_header(tile: u32) -> Header {
    var header = headers[tile];
    @if(LOCAL_OFFSETS) header.offset += sums[tile / BLOCK];
    return header;
}

// Inclusive scan within a block, padded with zeroes up to the next 256.
// Keep all lanes at the barriers, including the partial final block.
@compute @workgroup_size(256)
fn local_scan(@builtin(global_invocation_id) thread: vec3<u32>,
              @builtin(local_invocation_index) lane: u32) {
    let i = thread.x;
    var n = 0u;
    if i < arrayLength(&headers) {
        n = atomicLoad(&cursors[i]);
        atomicStore(&cursors[i], 0u);
    }
    prefix[lane] = n;
    for (var stride = 1u; stride < BLOCK; stride *= 2u) {
        workgroupBarrier();
        var left = 0u;
        if lane >= stride { left = prefix[lane - stride]; }
        workgroupBarrier();
        prefix[lane] = checked_sum(prefix[lane], left);
    }
    if i < arrayLength(&headers) { headers[i] = Header(prefix[lane] - n, n); }
    if lane == BLOCK - 1u { sums[i / BLOCK] = prefix[lane]; }
}

// Plan 38. Allocate a contiguous logical range for each wave. The high
// half counts waves and the low half counts invocations (both <= 256).
// This avoids assuming local indices are in subgroup order. Allocation
// order can vary, but the tile read and written by each rank is identical.
@if(WAVE_SCAN) var<workgroup> ranges_claimed: atomic<u32>;
@if(WAVE_SCAN) @compute @workgroup_size(256)
fn wave_scan(@builtin(workgroup_id) group: vec3<u32>,
             @builtin(local_invocation_index) local: u32) {
    let width = subgroupAdd(1u);
    let rank = subgroupExclusiveAdd(1u);
    var claim = 0u;
    if rank == 0u { claim = atomicAdd(&ranges_claimed, 65536u + width); }
    let reservation = subgroupBroadcastFirst(claim);
    let wave = reservation >> 16u;
    let i = group.x * BLOCK + (reservation & 65535u) + rank;
    var n = 0u;
    if i < arrayLength(&headers) {
        n = atomicLoad(&cursors[i]);
        atomicStore(&cursors[i], 0u);
    }
    let before = subgroupExclusiveAdd(n);
    // Checking every step catches the first wrap even if the final sum fits.
    let end = checked_sum(before, n);
    if rank + 1u == width { prefix[wave] = end; }
    workgroupBarrier();
    if local == 0u {
        let waves = atomicLoad(&ranges_claimed) >> 16u;
        var carry = 0u;
        for (var w = 0u; w < waves; w++) {
            let total = prefix[w];
            prefix[w] = carry;
            carry = checked_sum(carry, total);
        }
        sums[group.x] = carry;
    }
    workgroupBarrier();
    if i < arrayLength(&headers) {
        headers[i] = Header(prefix[wave] + before, n);
    }
}

// One wave walks the block totals in chunks. A partial wave (including
// one smaller than this workgroup) advances by its actual active count.
// All lanes read each chunk before any in-place overwrite of their own slot.
@if(WAVE_SCAN) @compute @workgroup_size(32)
fn wave_totals(@builtin(local_invocation_index) local: u32) {
    if subgroupMin(local) != 0u { return; }
    let width = subgroupAdd(1u);
    let rank = subgroupExclusiveAdd(1u);
    var carry = 0u;
    var overflow = false;
    for (var base = 0u; base < arrayLength(&sums); base += width) {
        let i = base + rank;
        var n = 0u;
        if i < arrayLength(&sums) { n = sums[i]; }
        let start = carry + subgroupExclusiveAdd(n);
        overflow = overflow || start + n < start;
        if i < arrayLength(&sums) { sums[i] = start; }
        carry += subgroupAdd(n);
    }
    let wrapped = subgroupAny(overflow);
    if rank == 0u {
        if wrapped { atomicStore(&failed, 1u); }
        if atomicLoad(&failed) == 0u && carry > arrayLength(&ids) {
            atomicStore(&failed, 2u);
        }
    }
}

// At 1080p there are 127 block totals. Check the full range before any
// scatter writes. No CPU round trip is needed between passes.
@compute @workgroup_size(1)
fn scan_sums() {
    var sum = 0u;
    for (var i = 0u; i < arrayLength(&sums); i++) {
        let n = sums[i];
        sums[i] = sum;
        sum = checked_sum(sum, n);
    }
    if atomicLoad(&failed) == 0u && sum > arrayLength(&ids) {
        atomicStore(&failed, 2u);
    }
}

@compute @workgroup_size(256)
fn global_offsets(@builtin(global_invocation_id) thread: vec3<u32>) {
    let i = thread.x;
    if i < arrayLength(&headers) && rejected == 0u {
        headers[i].offset += sums[i / BLOCK];
    }
}

@compute @workgroup_size(128)
fn fill_tiles(@builtin(global_invocation_id) thread: vec3<u32>) {
    if rejected == 0u { visit(thread.x, true, TILE); }
}

// The same 8 x 8 sample layout as the dense control. Rank breaks ties
// explicitly because atomic insertion can permute the list on every run.
@compute @workgroup_size(8, 8)
fn shade_lists(@builtin(global_invocation_id) thread: vec3<u32>) {
    if any(thread.xy >= draw.size) || rejected != 0u { return; }
    let p = sample_xy(thread.xy, thread.z);
    let header = headers[tile_id(thread.xy / TILE, TILE)];
    var key = vec2<u32>(0u);
    var color = 0u;
    for (var j = 0u; j < header.count; j++) {
        let id = ids[header.offset + j];
        let b = records[id];
        let wins = b.depth > key.y || (b.depth == key.y && id + 1u > key.x);
        if wins && all(p >= b.lo) && all(p < b.hi) {
            key = vec2<u32>(id + 1u, b.depth);
            color = b.color;
        }
    }
    let index = (thread.y * draw.size.x + thread.x) * draw.samples + thread.z;
    @if(!NARROW && !WIDE) {
        keys[index] = key;
        colors[index] = color;
    }
    @if(NARROW) {
        let rank = key.x - 1u;
        let owner = 1u + 2u * (rank % draw.count) + rank / draw.count;
        let empty = vec2<u32>(bitcast<u32>(-1.0), 0u);
        keys[index] = select(vec2<u32>(key.y, owner), empty, key.x == 0u);
    }
    // Hit with no pending per-point effects. Its last two floats are zero.
    @if(WIDE) hits[index] = vec4<u32>(key.y, color, 0u, 0u);
}

// Stage 4D.2. Coarse bins use the same count, checked scan and scatter as
// flat lists. The list in each region contains original point ranks.
const REGION = 64u;
@compute @workgroup_size(128)
fn count_regions(@builtin(global_invocation_id) thread: vec3<u32>) {
    visit(thread.x, false, REGION);
}

@compute @workgroup_size(128)
fn fill_regions(@builtin(global_invocation_id) thread: vec3<u32>) {
    if rejected == 0u { visit(thread.x, true, REGION); }
}

@group(0) @binding(12) var<storage, read> region_headers: array<Header>;
@group(0) @binding(13) var<storage, read> region_ids: array<u32>;

// One lane per fine tile. Each Z slice handles a disjoint subset of
// the region list, so busy regions can run on several workgroups.
// Counts and IDs use the same half-open intersection on both visits.
fn refine(tile: vec2<u32>, group: vec3<u32>, slices: u32, scatter: bool) {
    let lo = tile * (TILE * 256u);
    if any(lo >= draw.size * 256u) || rejected != 0u { return; }
    let hi = lo + vec2<u32>(TILE * 256u);
    let region = region_headers[tile_id(group.xy, REGION)];
    let index = tile_id(tile, TILE);
    var count = 0u;
    for (var i = group.z; i < region.count; i += slices) {
        let id = region_ids[region.offset + i];
        let b = records[id];
        if all(b.lo < hi) && all(b.hi > lo) {
            if scatter {
                let slot = atomicAdd(&cursors[index], 1u);
                ids[headers[index].offset + slot] = id;
            } else {
                count++;
            }
        }
    }
    if count != 0u { atomicAdd(&cursors[index], count); }
}

@compute @workgroup_size(8, 8)
fn count_children(@builtin(global_invocation_id) thread: vec3<u32>,
                  @builtin(workgroup_id) group: vec3<u32>,
                  @builtin(num_workgroups) groups: vec3<u32>) {
    refine(thread.xy, group, groups.z, false);
}

@compute @workgroup_size(8, 8)
fn fill_children(@builtin(global_invocation_id) thread: vec3<u32>,
                 @builtin(workgroup_id) group: vec3<u32>,
                 @builtin(num_workgroups) groups: vec3<u32>) {
    refine(thread.xy, group, groups.z, true);
}
