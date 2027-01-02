// Stage 8B.1. Bin one or both footprints of every actor in the page.
// Reuse the flat scan over concatenated *actor* tiles. Two characters
// covering the same screen pixel never share a header or a winner.
import bevy_animated_pointclouds::shaders::raster::compact::{TILE, records, tile_header, ids, cursors, failed, rejected, keys, headers};
import bevy_animated_pointclouds::shaders::raster::footprint::{draw, locations, sample_xy};
import bevy_animated_pointclouds::shaders::raster::footprint::Candidate;

struct Region {
    origin: vec2<u32>, // screen tiles, inclusive
    extent: vec2<u32>,
    base: u32,         // first tile in this page
    first: u32,        // first candidate, main then outline
    count: u32,        // points in one layer
    actor: u32,        // stable slot for later composition
}
// 8D.4b. Keep directories and surfaces in 8 px units. Only the
// candidate lists use the finer row-major grid inside each actor.
@if(FOUR_PX) const BIN_SIDE = 4u;
@if(!FOUR_PX) const BIN_SIDE = TILE;

fn raster_region(row: Region) -> Region {
    @if(FOUR_PX) return Region(row.origin * 2u, row.extent * 2u,
        row.base * 4u, row.first, row.count, row.actor);
    @if(!FOUR_PX) return row;
}

@group(0) @binding(16) var<storage, read> regions: array<Region>;
@group(0) @binding(17) var<storage, read> opaque: array<u32>;

// Pilot only. Record the actual leader, lane and width separately for
// counting and scatter. Broadcast before rejecting tails or clipped ranks.
// One actor per workgroup row, 128 lanes per X workgroup.
@if(WAVE_AUDIT)
@group(0) @binding(18) var<storage, read_write> wave_tags: array<u32>;
@if(WAVE_AUDIT)
fn tag_wave(thread: vec3<u32>, lane: u32, width: u32, pass_index: u32) {
    let leader = subgroupBroadcastFirst(thread.x % 128u);
    let region = regions[thread.y];
    @if(MAIN_ONLY) if thread.x >= region.count { return; }
    @if(!MAIN_ONLY) if thread.x >= 2u * region.count { return; }
    wave_tags[2u * (region.first + thread.x) + pass_index] = leader | (lane << 8u) | (width << 16u);
}

fn bin_actor(thread: vec3<u32>, grid: vec3<u32>, scatter: bool) {
    // Single-view ranks span one region. Continue the dense point list
    // across dispatch rows, without the per-actor padding of projection.
    @if(SINGLE_VIEW) let region = regions[0];
    @if(SINGLE_VIEW) let point = thread.y * grid.x * 128u + thread.x;
    @if(!SINGLE_VIEW) let region = regions[thread.y];
    @if(!SINGLE_VIEW) let point = thread.x;
    // Guard the final partial group against reads from the next actor.
    @if(MAIN_ONLY) if point >= region.count { return; }
    @if(!MAIN_ONLY) if point >= 2u * region.count { return; }
    let rank = region.first + point;
    visit_actor(region, records[rank], rank, scatter);
}

// The alternate cutoffs are confined to the supervised single-view trial.
@if(FINE16) const FINE_LIMIT = 16u;
@if(FINE32) const FINE_LIMIT = 32u;
@if(FINE128) const FINE_LIMIT = 128u;
@if(!FINE16 && !FINE32 && !FINE128) const FINE_LIMIT = 64u;
@if(COARSE4) const REGION_LIMIT = 4u;
@if(COARSE16) const REGION_LIMIT = 16u;
@if(!COARSE4 && !COARSE16) const REGION_LIMIT = 64u;

fn region_bin(extent: vec2<u32>, tile: vec2<u32>) -> u32 {
    return extent.x * extent.y + (tile.y / 8u) * ((extent.x + 7u) / 8u) + tile.x / 8u;
}

// Headers are ordered fine, regional, global. On overflow discard the fine
// prefix and rebase the surviving lists. If even those exceed capacity,
// collapse all oversized footprints to one global entry per source point.
fn collapse_regions(first: u32, global: u32) -> bool {
    let tail = tile_header(global);
    return tail.offset + tail.count - first > arrayLength(&ids);
}

@if(REGIONAL)
fn bin_large(extent: vec2<u32>, start: vec2<u32>, last: vec2<u32>,
             rank: u32, scatter: bool, recovering: bool) {
    let global = arrayLength(&headers) - 1u;
    var base = 0u;
    if recovering {
        base = tile_header(extent.x * extent.y).offset;
        if collapse_regions(base, global) {
            ids[atomicAdd(&cursors[global], 1u)] = rank;
            return;
        }
    }
    let span = last / 8u - start / 8u + 1u;
    if span.x * span.y > REGION_LIMIT {
        let slot = atomicAdd(&cursors[global], 1u);
        if scatter { ids[tile_header(global).offset - base + slot] = rank; }
        return;
    }
    for (var y = start.y / 8u; y <= last.y / 8u; y++) {
        for (var x = start.x / 8u; x <= last.x / 8u; x++) {
            let bin = region_bin(extent, vec2<u32>(x, y) * 8u);
            let slot = atomicAdd(&cursors[bin], 1u);
            if scatter { ids[tile_header(bin).offset - base + slot] = rank; }
        }
    }
}

// Count and scatter must agree on clipping, tile edges and actor ownership.
fn visit_actor(row_info: Region, b: Candidate, rank: u32, scatter: bool) {
    let region = raster_region(row_info);
    if any(b.hi <= b.lo) { return; }

    // Fixed-point footprints use a half-open upper edge. An unexpected
    // footprint invalidates the page instead of clipping a limb or
    // indexing the next actor. The next scan checks total ID capacity.
    let start = b.lo / (256u * BIN_SIDE);
    let last = (b.hi - vec2<u32>(1u)) / (256u * BIN_SIDE);
    if any(start < region.origin) || any(last >= region.origin + region.extent) {
        atomicStore(&failed, 3u);
        return;
    }
    // The single-view host cannot read a failed page back before presenting.
    // A large footprint uses at most 64 regions or a single global entry.
    // The flat comparison sends every large footprint to the global list.
    @if(SINGLE_VIEW) {
        let span = last - start + 1u;
        if span.x * span.y > FINE_LIMIT {
            @if(REGIONAL) bin_large(region.extent, start, last, rank, scatter, false);
            @if(!REGIONAL) {
                let wide = region.extent.x * region.extent.y;
                let slot = atomicAdd(&cursors[wide], 1u);
                if scatter { ids[tile_header(wide).offset + slot] = rank; }
            }
            return;
        }
    }
    for (var y = start.y; y <= last.y; y++) {
        let row = region.base + (y - region.origin.y) * region.extent.x;
        for (var x = start.x; x <= last.x; x++) {
            let tile = row + (x - region.origin.x);
            let slot = atomicAdd(&cursors[tile], 1u);
            if scatter { ids[tile_header(tile).offset + slot] = rank; }
        }
    }
}

// Plan 38, 3B.3. Each variant has a compile-time cap. All executing lanes
// take part until the last round, even after their own destination retires.
@if(GROUPED_COUNT)
fn grouped_increment(tile: u32, live: bool, lane: u32, fallback: u32) -> u32 {
    @if(ROUNDS_1) const rounds = 1u;
    @if(ROUNDS_2) const rounds = 2u;
    @if(ROUNDS_3) const rounds = 3u;
    @if(ROUNDS_4) const rounds = 4u;
    var pending = live;
    var increment = 0u;
    for (var i = 0u; i < rounds; i++) {
        let leader = subgroupMin(select(0xffffffffu, lane, pending));
        // Exhausted waves still shuffle from an executing lane.
        let chosen = subgroupShuffle(tile, select(leader, fallback, leader == 0xffffffffu));
        let member = pending && tile == chosen;
        let writers = subgroupAdd(u32(member));
        increment = select(increment, writers, lane == leader);
        pending = pending && !member;
    }
    // The leader writes once for its entire group. Every ungrouped writer
    // still contributes one reference, including duplicate remaining tiles.
    return select(increment, 1u, pending);
}

// Isolated fixture. Skip the first lane and cycle through five destinations
// so even cap four leaves a direct remainder. Report the addend per lane.
@if(CHECK_GROUPS)
@compute @workgroup_size(128)
fn check_grouped_writes(@builtin(local_invocation_index) local: u32,
                        @builtin(subgroup_invocation_id) lane: u32) {
    let index = subgroupExclusiveAdd(1u);
    let size = subgroupAdd(1u);
    let amount = grouped_increment(index % 5u, index > 0u, lane, subgroupBroadcastFirst(lane));
    atomicStore(&cursors[3u * local], index);
    atomicStore(&cursors[3u * local + 1u], size);
    atomicStore(&cursors[3u * local + 2u], amount);
}

// Stage 3B.5. Each elected writer reserves a contiguous slice in its
// own tile. A member's exclusive rank counts only earlier members, even
// when other tiles or inactive lanes are interleaved. Every executing
// lane must reach both shuffles, including those retired in round one.
@if(GROUPED_SCATTER)
fn grouped_slot(tile: u32, live: bool, lane: u32, fallback: u32) -> u32 {
    var pending = live;
    var slot = 0u;
    for (var i = 0u; i < 2u; i++) {
        let leader = subgroupMin(select(0xffffffffu, lane, pending));
        let source = select(leader, fallback, leader == 0xffffffffu);
        let chosen = subgroupShuffle(tile, source);
        let member = pending && tile == chosen;
        let writers = subgroupAdd(u32(member));
        let offset = subgroupExclusiveAdd(u32(member));
        var base = 0u;
        // B shares the absolute start. Only a real leader may dereference
        // its tile, since a retired or tail lane can have an invalid index.
        if lane == leader {
            base = atomicAdd(&cursors[tile], writers);
            @if(LEADER_BASE) base += tile_header(tile).offset;
        }
        let start = subgroupShuffle(base, source);
        slot = select(slot, start + offset, member);
        pending = pending && !member;
    }
    if pending {
        slot = atomicAdd(&cursors[tile], 1u);
        @if(LEADER_BASE) slot += tile_header(tile).offset;
    }
    return slot;
}

@if(GROUPED_COUNT)
@compute @workgroup_size(128)
fn bin_grouped_tiles(
    @builtin(global_invocation_id) thread: vec3<u32>,
    @builtin(subgroup_invocation_id) lane: u32,
) {
    let region = regions[thread.y];
    @if(MAIN_ONLY) let count = region.count;
    @if(!MAIN_ONLY) let count = 2u * region.count;
    // A failed scan disables every write. Tail lanes participate with
    // an empty candidate so they never read the next actor's records.
    @if(GROUPED_SCATTER) let valid = atomicLoad(&failed) == 0u;
    @if(!GROUPED_SCATTER) let valid = true;
    var b = Candidate();
    if valid && thread.x < count {
        b = records[region.first + thread.x];
    }
    visit_grouped(region, b, region.first + thread.x, lane);
}

// Split and fused kernels share the same tile bounds and fallback writes.
// Every lane must reach the wave operations, including empty spans.
@if(GROUPED_COUNT)
fn visit_grouped(row_info: Region, b: Candidate, rank: u32, lane: u32) {
    let region = raster_region(row_info);
    var base = 0u;
    var span = vec2<u32>(0u);
    if all(b.hi > b.lo) {
        let start = b.lo / (256u * BIN_SIDE);
        let last = (b.hi - vec2<u32>(1u)) / (256u * BIN_SIDE);
        if any(start < region.origin) || any(last >= region.origin + region.extent) {
            atomicStore(&failed, 3u);
        } else {
            let local = start - region.origin;
            base = region.base + local.y * region.extent.x + local.x;
            span = last - start + vec2<u32>(1u);
        }
    }

    // Iterate offsets together, even if the widest and tallest footprints
    // belong to different lanes. Only live lanes may index the cursor array.
    let fallback = subgroupBroadcastFirst(lane);
    let bounds = subgroupMax(span);
    for (var y = 0u; y < bounds.y; y++) {
        let row = base + y * region.extent.x;
        for (var x = 0u; x < bounds.x; x++) {
            let tile = row + x;
            let live = x < span.x && y < span.y;
            @if(!GROUPED_SCATTER) let amount = grouped_increment(tile, live, lane, fallback);
            @if(!GROUPED_SCATTER) if amount > 0u { atomicAdd(&cursors[tile], amount); }
            @if(GROUPED_SCATTER) let slot = grouped_slot(tile, live, lane, fallback);
            @if(GROUPED_SCATTER) if live {
                @if(LEADER_BASE) ids[slot] = rank;
                @if(!LEADER_BASE) ids[tile_header(tile).offset + slot] = rank;
            }
        }
    }
}

@compute @workgroup_size(128)
fn count_actor_tiles(
    @builtin(global_invocation_id) thread: vec3<u32>,
    @builtin(num_workgroups) grid: vec3<u32>,
    @if(WAVE_AUDIT) @builtin(subgroup_invocation_id) lane: u32,
    @if(WAVE_AUDIT) @builtin(subgroup_size) width: u32,
) {
    @if(WAVE_AUDIT) tag_wave(thread, lane, width, 0u);
    bin_actor(thread, grid, false);
}

// A capacity miss (status 2) leaves valid counts but no usable local
// lists. Clear packed winners only in that case, before any atomic writes.
@if(RECOVER) @compute @workgroup_size(8, 8)
fn clear_recovery(@builtin(workgroup_id) group: vec3<u32>,
                  @builtin(num_workgroups) grid: vec3<u32>,
                  @builtin(local_invocation_index) lane: u32) {
    if rejected != 2u { return; }
    let first = ((group.y * grid.x + group.x) * 64u + lane) * 4u;
    for (var s = 0u; s < 4u; s++) { keys[first + s] = vec2<u32>(0u); }
}

// A separate pipeline binds the same raw surface as atomic depth/rank
// pairs. Rank is one-based and occupies the low word, just as in packed
// workgroup arbitration. No temporary full-screen allocation is needed.
@if(RECOVER) @group(0) @binding(21) var<storage, read_write> direct: array<atomic<u64>>;
@if(RECOVER)
fn recover_point(rank: u32) {
    let region = regions[0];
    if rank >= region.count { return; }
    let b = records[rank];
    if any(b.hi <= b.lo) { return; }
    let last = b.hi - vec2<u32>(1u);
    let span = last / (256u * TILE) - b.lo / (256u * TILE) + 1u;
    if span.x * span.y > FINE_LIMIT {
        // Even on a miss there is space for one entry per source point.
        // Keep large squares tile-parallel and start the shared list at 0.
        @if(REGIONAL) bin_large(region.extent, b.lo / (256u * TILE), last / (256u * TILE), rank, true, true);
        @if(!REGIONAL) {
            let wide = region.extent.x * region.extent.y;
            ids[atomicAdd(&cursors[wide], 1u)] = rank;
        }
        return;
    }
    let key = (u64(b.depth) << 32u) | u64(rank + 1u);
    for (var y = b.lo.y / 256u; y <= last.y / 256u; y++) {
        for (var x = b.lo.x / 256u; x <= last.x / 256u; x++) {
            let tile = (y / TILE) * region.extent.x + x / TILE;
            let first = ((tile * TILE + y % TILE) * TILE + x % TILE) * 4u;
            for (var s = 0u; s < 4u; s++) {
                let p = vec2<u32>(x, y) * 256u + locations[s];
                if all(p >= b.lo) && all(p < b.hi) {
                    atomicMax(&direct[first + s], key);
                }
            }
        }
    }
}

@compute @workgroup_size(128)
fn fill_actor_tiles(
    @builtin(global_invocation_id) thread: vec3<u32>,
    @builtin(num_workgroups) grid: vec3<u32>,
    @if(WAVE_AUDIT) @builtin(subgroup_invocation_id) lane: u32,
    @if(WAVE_AUDIT) @builtin(subgroup_size) width: u32,
) {
    @if(WAVE_AUDIT) tag_wave(thread, lane, width, 1u);
    let status = atomicLoad(&failed);
    if status == 0u { bin_actor(thread, grid, true); }
    @if(RECOVER) if status == 2u {
        recover_point(thread.y * grid.x * 128u + thread.x);
    }
}

// Both traversals preserve original main/outline ranks for exact depth ties.
// Convert the winning page rank to a one-based actor-local point and layer.
fn surface_key(region: Region, depth: u32, priority: u32) -> vec2<u32> {
    if priority == 0u { return vec2<u32>(bitcast<u32>(-1.0), 0u); }
    let local = priority - 1u - region.first;
    let owner = 1u + 2u * (local % region.count) + local / region.count;
    return vec2<u32>(depth, owner);
}

// One 8x8 group per actor tile and sample. Keep samples consecutive
// inside each tile. Empty, padded and invalid samples overwrite old data.
@compute @workgroup_size(8, 8)
fn shade_actor_tiles(@builtin(workgroup_id) group: vec3<u32>,
                     @builtin(local_invocation_id) lane: vec3<u32>) {
    let region = regions[group.z / 4u];
    if any(group.xy >= region.extent) { return; }
    let sample_id = group.z % 4u;
    let tile = region.base + group.y * region.extent.x + group.x;
    let index = ((tile * TILE + lane.y) * TILE + lane.x) * 4u + sample_id;
    let pixel = (region.origin + group.xy) * TILE + lane.xy;
    var winner = vec2<u32>(bitcast<u32>(-1.0), 0u);
    if rejected == 0u && all(pixel < draw.size) {
        let p = sample_xy(pixel, sample_id);
        let header = tile_header(tile);
        var depth = opaque[(pixel.y * draw.size.x + pixel.x) * 4u + sample_id];
        var priority = 0u;
        for (var i = 0u; i < header.count; i++) {
            let rank = ids[header.offset + i];
            let b = records[rank];
            // Reverse Z, including equality with opaque scene depth.
            // The original rank breaks ties regardless of scatter order.
            if (b.depth > depth || (b.depth == depth && rank + 1u > priority))
                && all(p >= b.lo) && all(p < b.hi) {
                depth = b.depth;
                priority = rank + 1u;
            }
        }
        winner = surface_key(region, depth, priority);
    }
    keys[index] = winner;
}

// 8D.2. One thread owns all four samples of a pixel. Each vector component
// keeps the original sample order, including the independent opaque depths.
@compute @workgroup_size(8, 8)
fn shade_actor_pixels(@builtin(workgroup_id) group: vec3<u32>,
                      @builtin(local_invocation_id) lane: vec3<u32>) {
    let region = regions[group.z];
    if any(group.xy >= region.extent) { return; }
    let tile = region.base + group.y * region.extent.x + group.x;
    let index = ((tile * TILE + lane.y) * TILE + lane.x) * 4u;
    let pixel = (region.origin + group.xy) * TILE + lane.xy;
    var depth = vec4<u32>(0u);
    var priority = vec4<u32>(0u);
    if rejected == 0u && all(pixel < draw.size) {
        let base = (pixel.y * draw.size.x + pixel.x) * 4u;
        depth = vec4<u32>(opaque[base], opaque[base + 1u], opaque[base + 2u], opaque[base + 3u]);
        let sx = vec4<u32>(pixel.x * 256u) + vec4<u32>(locations[0].x, locations[1].x, locations[2].x, locations[3].x);
        let sy = vec4<u32>(pixel.y * 256u) + vec4<u32>(locations[0].y, locations[1].y, locations[2].y, locations[3].y);
        let header = tile_header(tile);
        for (var i = 0u; i < header.count; i++) {
            let rank = ids[header.offset + i];
            let b = records[rank];
            // Half-open bounds give an exact four-lane coverage mask.
            let covered = (sx >= vec4<u32>(b.lo.x)) & (sx < vec4<u32>(b.hi.x))
                        & (sy >= vec4<u32>(b.lo.y)) & (sy < vec4<u32>(b.hi.y));
            if !any(covered) { continue; }
            let z = vec4<u32>(b.depth);
            let order = vec4<u32>(rank + 1u);
            let wins = covered & ((z > depth) | ((z == depth) & (order > priority)));
            depth = select(depth, z, wins);
            priority = select(priority, order, wins);
        }
    }
    // Overwrite every slot, even for a rejected page or partial edge tile.
    for (var s = 0u; s < 4u; s++) {
        keys[index + s] = surface_key(region, depth[s], priority[s]);
    }
}
