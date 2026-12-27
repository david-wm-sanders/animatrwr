// 8D.3. One workgroup per actor tile, one list entry per lane per round.
// Keep the same four independent sample winners as the pixel traversal.
import bevy_voxel_anim::shaders::raster::atlas::{regions, opaque, surface_key, raster_region, BIN_SIDE};
import bevy_voxel_anim::shaders::raster::compact::{TILE, records, tile_header, ids, rejected, keys, headers, sums, BLOCK};
import bevy_voxel_anim::shaders::raster::footprint::{draw, locations};

// WebGPU zero-initialises workgroup memory. Rank + 1 distinguishes a
// winner at depth zero from a sample that nobody covered. A packed
// 4 px tile has 64 samples (512 B). Change lane count independently.
@if(SHORT_GROUP) const LANES = 32u;
@if(!SHORT_GROUP) const LANES = 64u;
@if(!PACKED)
var<workgroup> depths: array<atomic<u32>, 256>;
@if(!PACKED)
var<workgroup> priorities: array<atomic<u32>, 256>;
@if(LOCAL_TILE) const CLIP_SIDE = 4u;
@if(!LOCAL_TILE) const CLIP_SIDE = BIN_SIDE;
@if(LOCAL_TILE && !REUSE) const STRIDE = 16u;
@if(!LOCAL_TILE || REUSE) const STRIDE = LANES;
@if(REUSE) var<workgroup> winners: array<atomic<u64>, 64>;
@if(PACKED && !REUSE)
var<workgroup> winners: array<atomic<u64>, BIN_SIDE * BIN_SIDE * 4u>;

@if(!PACKED)
fn compete(slot: u32, z: u32, rank: u32, ties: bool) {
    if !ties {
        atomicMax(&depths[slot], z);
    } else if z == atomicLoad(&depths[slot]) {
        atomicMax(&priorities[slot], rank + 1u);
    }
}

@if(PACKED)
fn compete(slot: u32, z: u32, rank: u32, ties: bool) {
    atomicMax(&winners[slot], (u64(z) << 32u) | u64(rank + 1u));
}

@if(!PACKED)
fn result(slot: u32) -> vec2<u32> {
    return vec2<u32>(atomicLoad(&depths[slot]), atomicLoad(&priorities[slot]));
}

@if(PACKED)
fn result(slot: u32) -> vec2<u32> {
    let key = atomicLoad(&winners[slot]);
    return vec2<u32>(u32(key >> 32u), u32(key));
}

// 8D.6a. Freeze four conservative bounds after a short prefix. Each
// pixel contributes its farthest sample. An uncovered sample reads zero,
// so a hole disables rejection for that whole quadrant. Later winners
// can only move nearer. Opaque scene depth stays in publish_parent.
@if(DEPTH_REJECT && !LATER) const PREFIX = 8u;
@if(DEPTH_REJECT && LATER) const PREFIX = 16u;
@if(DEPTH_REJECT) var<workgroup> inverse_min: array<atomic<u32>, 4>;
@if(AUDIT_REJECT || AUDIT_WRITES) @group(0) @binding(18) var<storage, read_write> tests: array<atomic<u32>>;

@if(DEPTH_REJECT)
fn reduce_pixel(lane: u32) {
    var z = 0xffffffffu;
    for (var s = 0u; s < 4u; s++) {
        z = min(z, result(lane * 4u + s).x);
    }
    let quadrant = (lane % TILE) / 4u + (lane / TILE) / 4u * 2u;
    @if(!WAVE_DEPTH) atomicMax(&inverse_min[quadrant], ~z);
    @if(WAVE_DEPTH) {
        // Do not infer quadrant membership from the subgroup lane number.
        // An absent quadrant contributes nothing. Missing samples contribute
        // zero depth, disabling rejection exactly as in the portable path.
        let leader = subgroupBroadcastFirst(lane);
        for (var q = 0u; q < 4u; q++) {
            let bound = subgroupMin(select(0xffffffffu, z, quadrant == q));
            if lane == leader && bound != 0xffffffffu {
                atomicMax(&inverse_min[q], ~bound);
            }
        }
        @if(VOTE_TAIL) {
            let settled = subgroupAll(z > atomicLoad(&tail_max));
            if lane == leader && !settled { atomicStore(&keep_tail, 1u); }
        }
        @if(AUDIT_REJECT) atomicMax(&reference_min[quadrant], ~z);
    }
}

// Prefix winners and suffix maxima are independent. Publish both before
// the first barrier, then use the second barrier to combine wave votes.
@if(VOTE_TAIL) var<workgroup> tail_max: atomic<u32>;
@if(VOTE_TAIL) var<workgroup> keep_tail: atomic<u32>;
@if(WAVE_DEPTH && AUDIT_REJECT) var<workgroup> reference_min: array<atomic<u32>, 4>;

@if(VOTE_TAIL)
fn measure_tail(tile: u32, enabled: bool, lane: u32) {
    var nearest = 0u;
    if enabled {
        let h = tile_header(tile);
        for (var i = PREFIX + lane; i < h.count; i += LANES) {
            nearest = max(nearest, records[ids[h.offset + i]].depth);
        }
    }
    let bound = subgroupMax(nearest);
    if lane == subgroupBroadcastFirst(lane) { atomicMax(&tail_max, bound); }
}

@if(DEPTH_REJECT)
fn visit_tail(tile: u32, origin: vec2<u32>, lane: u32) {
    @if(WAVE_DEPTH && AUDIT_REJECT) {
        if lane < 4u && atomicLoad(&reference_min[lane]) != atomicLoad(&inverse_min[lane]) {
            atomicAdd(&tests[7], 1u);
        }
    }
    @if(VOTE_TAIL) {
        let stop = atomicLoad(&keep_tail) == 0u;
        @if(AUDIT_REJECT) {
            let h = tile_header(tile);
            if lane == 0u && h.count > PREFIX {
                atomicAdd(&tests[4], 1u);
                if stop {
                    atomicAdd(&tests[5], 1u);
                    atomicAdd(&tests[6], h.count - PREFIX);
                }
            }
            // Replay skipped references only in the audit. Each must also
            // pass the more precise per-footprint test. No winner may change.
            if stop {
                for (var i = PREFIX + lane; i < h.count; i += LANES) {
                    let b = records[ids[h.offset + i]];
                    for (var q = 0u; q < 4u; q++) {
                        if b.depth >= (~atomicLoad(&inverse_min[q])) { atomicAdd(&tests[7], 1u); }
                    }
                    let lo = max(b.lo / 256u, origin);
                    let hi = min((b.hi - 1u) / 256u + 1u, origin + TILE);
                    let cost = (hi.x - lo.x) * (hi.y - lo.y) * 4u;
                    atomicAdd(&tests[0], 1u);
                    atomicAdd(&tests[1], cost);
                    atomicAdd(&tests[2], 1u);
                    atomicAdd(&tests[3], cost);
                }
            }
        }
        if stop { return; }
    }
    visit_range(tile, origin, lane, false, 0u, TILE, LANES, PREFIX, 0xffffffffu);
}

// A clipped box may span one, two or all four quadrants. Its corners
// enumerate exactly that set. A depth tie must reach the rank comparison.
@if(DEPTH_REJECT)
fn hidden(lo: vec2<u32>, hi: vec2<u32>, z: u32) -> bool {
    let a = lo / 4u;
    let b = (hi - 1u) / 4u;
    let top = max(atomicLoad(&inverse_min[a.x + 2u * a.y]),
                  atomicLoad(&inverse_min[b.x + 2u * a.y]));
    let bottom = max(atomicLoad(&inverse_min[a.x + 2u * b.y]),
                     atomicLoad(&inverse_min[b.x + 2u * b.y]));
    return z < (~max(top, bottom));
}

fn visit(tile: u32, origin: vec2<u32>, lane: u32, ties: bool, base: u32,
         side: u32, stride: u32) {
    visit_range(tile, origin, lane, ties, base, side, stride, 0u, 0xffffffffu);
}

fn visit_range(tile: u32, origin: vec2<u32>, lane: u32, ties: bool, base: u32,
                 side: u32, stride: u32, start: u32, end: u32) {
    @if(!BROADCAST_BASE && !SKIP_EMPTY) let header = tile_header(tile);
    @if(BROADCAST_BASE || SKIP_EMPTY) var header = headers[tile];
    // Leave only the candidate walk. Even empty tiles must still reach
    // the caller's barrier and publish zero winners over the previous frame.
    @if(SKIP_EMPTY) if header.count == 0u { return; }
    @if(SKIP_EMPTY && LOCAL_OFFSETS) header.offset += sums[tile / BLOCK];
    // 8D review. Only packed shading gives all active lanes the same tile.
    // The workgroup lane identifies the first active invocation even on
    // machines where the subgroup width or the lane mapping differs.
    @if(BROADCAST_BASE) {
        var block_start = 0u;
        if lane == subgroupBroadcastFirst(lane) { block_start = sums[tile / BLOCK]; }
        header.offset += subgroupBroadcastFirst(block_start);
    }
    let limit = min(origin + vec2<u32>(side), draw.size);
    for (var i = start + lane; i < min(end, header.count); i += stride) {
        let rank = ids[header.offset + i];
        let b = records[rank];
        // Binning excludes empty records. Subtract one fixed-point unit
        // so an exact upper edge never adds a pixel to the half-open box.
        let lo = max(b.lo >> vec2<u32>(8u), origin);
        let hi = min(((b.hi - vec2<u32>(1u)) >> vec2<u32>(8u)) + vec2<u32>(1u), limit);
        @if(LOCAL_TILE) if side == 4u && any(lo >= hi) { continue; }
        // A large footprint in the shared bin can miss this tile entirely.
        @if(SINGLE_VIEW) if any(lo >= hi) { continue; }
        @if(DEPTH_REJECT) {
            let skip = start != 0u && hidden(lo - origin, hi - origin, b.depth);
            @if(AUDIT_REJECT) {
                let cost = (hi.x - lo.x) * (hi.y - lo.y) * 4u;
                atomicAdd(&tests[0], 1u);
                atomicAdd(&tests[1], cost);
                if skip {
                    atomicAdd(&tests[2], 1u);
                    atomicAdd(&tests[3], cost);
                }
            }
            if skip { continue; }
        }
        for (var y = lo.y; y < hi.y; y++) {
            for (var x = lo.x; x < hi.x; x++) {
                let first = base + ((y - origin.y) * side + x - origin.x) * 4u;
                let corner = vec2<u32>(x, y) * 256u;
                for (var s = 0u; s < 4u; s++) {
                    // The single-sample control duplicates the centre across the
                    // four internal slots. Only the first reaches the attachment.
                    @if(CENTRE_ONLY) let p = corner + vec2<u32>(128u);
                    @if(!CENTRE_ONLY) let p = corner + locations[s];
                    if all(p >= b.lo) && all(p < b.hi) {
                        @if(EARLY_SCENE) {
                            // Reverse Z. An exact tie survives just like GreaterEqual.
                            if b.depth < opaque[(y * draw.size.x + x) * 4u + s] { continue; }
                        }
                        compete(first + s, b.depth, rank, ties);
                    }
                }
            }
        }
    }
}

// 8D.6b. Walk clipped pixels in lockstep within a wave. Each lane owns
// one candidate in the current 64-reference round. Tails and shorter
// footprints participate with neutral values, including empty waves.
@if(LOCKSTEP)
fn visit_wave(tile: u32, enabled: bool, origin: vec2<u32>, lane: u32) {
    var offset = 0u;
    var n = 0u;
    if enabled {
        let h = tile_header(tile);
        offset = h.offset;
        n = h.count;
    }
    let leader = subgroupBroadcastFirst(lane);
    let end = subgroupMax(n);
    @if(AUDIT_WRITES) var writes = vec3<u32>(0u);
    @if(AUDIT_WRITES) var rounds = vec3<u32>(0u);
    for (var base = 0u; base < end; base += LANES) {
        let i = base + lane;
        var rank = 0u;
        var lo = origin;
        var extent = vec2<u32>(0u);
        var box_lo = vec2<u32>(0u);
        var box_hi = vec2<u32>(0u);
        var z = 0u;
        if i < n {
            rank = ids[offset + i];
            let b = records[rank];
            box_lo = b.lo;
            box_hi = b.hi;
            z = b.depth;
            lo = max(b.lo / 256u, origin);
            extent = min((b.hi - 1u) / 256u + 1u, origin + TILE) - lo;
        }
        let count = extent.x * extent.y;
        let limit = subgroupMax(count);
        var xy = lo;
        for (var pixel = 0u; pixel < limit; pixel++) {
            let delta = xy - origin;
            let dest = delta.y * TILE + delta.x;
            for (var s = 0u; s < 4u; s++) {
                let p = xy * 256u + locations[s];
                let hit = pixel < count && all(p >= box_lo) && all(p < box_hi);
                var emit = hit;
                @if(COMBINE) {
                    // Coalesce one address. Only a rank with the winning
                    // depth may win the tie. Other addresses write directly.
                    let chosen = subgroupMin(select(0xffffffffu, dest, hit));
                    let member = hit && dest == chosen;
                    let best = subgroupMax(select(0u, z, member));
                    let priority = subgroupMax(select(0u, rank + 1u, member && z == best));
                    emit = hit && (!member || rank + 1u == priority);
                }
                @if(AUDIT_WRITES) {
                    // Two 32-bit sets describe the 64 pixels, regardless
                    // of wave width. All lanes are on the same sample s.
                    let bit = select(0u, 1u << (dest % 32u), hit);
                    let low = subgroupOr(select(0u, bit, dest < 32u));
                    let high = subgroupOr(select(0u, bit, dest >= 32u));
                    let distinct = countOneBits(low) + countOneBits(high);
                    let hits = subgroupAdd(u32(hit));
                    writes += vec3<u32>(hits, distinct, subgroupAdd(u32(emit)));
                    rounds += vec3<u32>(u32(hits > 0u), u32(hits > distinct), u32(distinct > 1u));
                }
                if emit { compete(dest * 4u + s, z, rank, false); }
            }
            xy.x++;
            if xy.x == lo.x + extent.x {
                xy.x = lo.x;
                xy.y++;
            }
        }
    }
    @if(AUDIT_WRITES) {
        if lane == leader {
            for (var j = 0u; j < 3u; j++) {
                atomicAdd(&tests[j], writes[j]);
                atomicAdd(&tests[3u + j], rounds[j]);
            }
        }
    }
}

// All parent samples keep their original address, including the empty
// samples in a rejected page.
fn publish_parent(actor: u32, tile: u32, origin: vec2<u32>, lane: u32) {
    let region = regions[actor];
    // A single opaque depth applies to all candidates at this sample.
    // Under reverse Z, if the nearest loses, every other candidate loses.
    let pixel = origin + vec2<u32>(lane % TILE, lane / TILE);
    for (var s = 0u; s < 4u; s++) {
        let slot = lane * 4u + s;
        let pair = result(slot);
        var priority = 0u;
        if pair.y != 0u && pair.x >= opaque[(pixel.y * draw.size.x + pixel.x) * 4u + s] {
            priority = pair.y;
        }
        keys[tile * 256u + slot] = surface_key(region, pair.x, priority);
    }
}

@if(!FOUR_PX && !LOCAL_TILE) @compute @workgroup_size(8, 8)
fn shade_candidates(@builtin(workgroup_id) group: vec3<u32>,
                    @builtin(local_invocation_index) lane: u32) {
    let region = regions[group.z];
    let live = all(group.xy < region.extent);
    let tile = region.base + group.y * region.extent.x + group.x;
    let origin = (region.origin + group.xy) * TILE;
    let active_tile = live && rejected == 0u;
    @if(LOCKSTEP) visit_wave(tile, active_tile, origin, lane);
    @if(!DEPTH_REJECT && !LOCKSTEP)
    if active_tile { visit(tile, origin, lane, false, 0u, CLIP_SIDE, STRIDE); }
    @if(DEPTH_REJECT) {
        if active_tile { visit_range(tile, origin, lane, false, 0u, TILE, LANES, 0u, PREFIX); }
        @if(VOTE_TAIL) measure_tail(tile, active_tile, lane);
        workgroupBarrier();
        reduce_pixel(lane);
        workgroupBarrier();
        if active_tile { visit_tail(tile, origin, lane); }
    }
    @if(SINGLE_VIEW) if active_tile {
        visit(region.extent.x * region.extent.y, origin, lane, false, 0u, TILE, LANES);
    }
    // Keep barriers uniform even for rejected, empty and padded groups.
    @if(!PACKED)
    {
        workgroupBarrier();
        if active_tile { visit(tile, origin, lane, true, 0u, CLIP_SIDE, STRIDE); }
    }
    workgroupBarrier();
    if !live { return; }

    publish_parent(group.z, tile, origin, lane);
}

// One group per child, one lane per sample (two samples for 32 lanes).
// Publish directly into the 8 px parent so contours and resolve see the
// same owners in the same order. No other child writes this quadrant.
@if(FOUR_PX) @compute @workgroup_size(LANES)
fn shade_quadrant(@builtin(workgroup_id) group: vec3<u32>,
                  @builtin(local_invocation_index) lane: u32) {
    let parent = regions[group.z];
    let region = raster_region(parent);
    let live = all(group.xy < region.extent);
    let tile = region.base + group.y * region.extent.x + group.x;
    let origin = (region.origin + group.xy) * BIN_SIDE;
    if live && rejected == 0u { visit(tile, origin, lane, false, 0u, CLIP_SIDE, STRIDE); }
    workgroupBarrier();
    if !live { return; }

    let surface = parent.base + (group.y / 2u) * parent.extent.x + group.x / 2u;
    for (var slot = lane; slot < 64u; slot += LANES) {
        publish_child(group.z, surface, origin, slot, 0u);
    }
}

// 8D.4c. Each child clips the original list to its 4 px square. It
// retains the input rank even when the footprint crosses both midlines.
// Local and sequential paths keep the 8 px global headers and output.
@if(LOCAL_TILE)
fn child_origin(origin: vec2<u32>, child: u32) -> vec2<u32> {
    return origin + vec2<u32>(child % 2u, child / 2u) * 4u;
}

@if(LOCAL_TILE || FOUR_PX)
fn publish_child(actor: u32, tile: u32, origin: vec2<u32>, slot: u32, base: u32) {
    let pixel = origin + vec2<u32>((slot / 4u) % 4u, slot / 16u);
    let pair = result(base + slot);
    let dst = (tile * 64u + (pixel.y % TILE) * TILE + pixel.x % TILE) * 4u + slot % 4u;
    let depth = (pixel.y * draw.size.x + pixel.x) * 4u + slot % 4u;
    var priority = 0u;
    if pair.y != 0u && pair.x >= opaque[depth] { priority = pair.y; }
    keys[dst] = surface_key(regions[actor], pair.x, priority);
}

// 8D.4d. The width flag is decided once per actor in the current view.
// The list control reads the exact count after scatter. Neither decision
// depends on which candidate happened to win the first scatter slot.
@if(BY_WIDTH) @group(0) @binding(18) var<storage, read> split_actor: array<u32>;

@if(LOCAL_TILE) @compute @workgroup_size(8, 8)
fn shade_local(@builtin(workgroup_id) group: vec3<u32>,
               @builtin(local_invocation_index) lane: u32) {
    let row = regions[group.z];
    let live = all(group.xy < row.extent);
    let tile = row.base + group.y * row.extent.x + group.x;
    let origin = (row.origin + group.xy) * TILE;
    let enabled = live && rejected == 0u;
    @if(!REUSE)
    {
        // Four disjoint 16-lane teams share one barrier. Each team owns
        // 64 winner slots and publishes one pixel per lane.
        let child = lane / 16u;
        let first = child * 64u;
        let start = child_origin(origin, child);
        @if(BY_WIDTH) let split = split_actor[row.actor] != 0u;
        @if(BY_LENGTH) var split = false;
        @if(BY_LENGTH) if enabled {
            let n = tile_header(tile).count;
            split = n > 0u && n <= 32u;
        }
        @if(!BY_WIDTH && !BY_LENGTH) let split = true;
        if enabled {
            if split {
                visit(tile, start, lane % 16u, false, first, CLIP_SIDE, STRIDE);
            } else {
                visit(tile, origin, lane, false, 0u, TILE, LANES);
            }
        }
        // Both layouts use 256 slots. Each group chooses a single layout
        // before competing and all lanes cross the same barrier.
        workgroupBarrier();
        if !live { return; }
        if !split {
            publish_parent(group.z, tile, origin, lane);
        } else {
            for (var s = 0u; s < 4u; s++) {
                publish_child(group.z, tile, start, (lane % 16u) * 4u + s, first);
            }
        }
    }
    @if(REUSE)
    {
        // The same lane reads and clears its slot. Synchronise before
        // letting other lanes compete in it again. No final clear.
        for (var child = 0u; child < 4u; child++) {
            let start = child_origin(origin, child);
            if enabled { visit(tile, start, lane, false, 0u, CLIP_SIDE, STRIDE); }
            workgroupBarrier();
            if live { publish_child(group.z, tile, start, lane, 0u); }
            if child < 3u {
                atomicStore(&winners[lane], u64(0u));
                workgroupBarrier();
            }
        }
    }
}
