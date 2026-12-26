// 8D.3. One workgroup per actor tile, one list entry per lane per round.
// Keep the same four independent sample winners as the pixel traversal.
import bevy_voxel_anim::trial::atlas::{regions, opaque, surface_key, raster_region, BIN_SIDE};
import bevy_voxel_anim::trial::compact::{TILE, records, tile_header, ids, rejected, keys};
import bevy_voxel_anim::trial::footprint::{draw, locations};

// WebGPU zero-initialises workgroup memory. Rank + 1 distinguishes a
// winner at depth zero from a sample that nobody covered. A packed
// 4 px tile has 64 samples (512 B). Change lane count independently.
@if(SHORT_GROUP) const LANES = 32u;
@if(!SHORT_GROUP) const LANES = 64u;
@if(!PACKED)
var<workgroup> depths: array<atomic<u32>, 256>;
@if(!PACKED)
var<workgroup> priorities: array<atomic<u32>, 256>;
@if(PACKED)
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

fn visit(tile: u32, origin: vec2<u32>, lane: u32, ties: bool) {
    let header = tile_header(tile);
    let limit = min(origin + vec2<u32>(BIN_SIDE), draw.size);
    for (var i = lane; i < header.count; i += LANES) {
        let rank = ids[header.offset + i];
        let b = records[rank];
        // Binning excludes empty records. Subtract one fixed-point unit
        // so an exact upper edge never adds a pixel to the half-open box.
        let lo = max(b.lo >> vec2<u32>(8u), origin);
        let hi = min(((b.hi - vec2<u32>(1u)) >> vec2<u32>(8u)) + vec2<u32>(1u), limit);
        for (var y = lo.y; y < hi.y; y++) {
            for (var x = lo.x; x < hi.x; x++) {
                let first = ((y - origin.y) * BIN_SIDE + x - origin.x) * 4u;
                let corner = vec2<u32>(x, y) * 256u;
                for (var s = 0u; s < 4u; s++) {
                    let p = corner + locations[s];
                    if all(p >= b.lo) && all(p < b.hi) {
                        compete(first + s, b.depth, rank, ties);
                    }
                }
            }
        }
    }
}

@if(!FOUR_PX) @compute @workgroup_size(8, 8)
fn shade_candidates(@builtin(workgroup_id) group: vec3<u32>,
                    @builtin(local_invocation_index) lane: u32) {
    let region = regions[group.z];
    let live = all(group.xy < region.extent);
    let tile = region.base + group.y * region.extent.x + group.x;
    let origin = (region.origin + group.xy) * TILE;
    let active_tile = live && rejected == 0u;
    if active_tile { visit(tile, origin, lane, false); }
    // Keep barriers uniform even for rejected, empty and padded groups.
    @if(!PACKED)
    {
        workgroupBarrier();
        if active_tile { visit(tile, origin, lane, true); }
    }
    workgroupBarrier();
    if !live { return; }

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
    if live && rejected == 0u { visit(tile, origin, lane, false); }
    workgroupBarrier();
    if !live { return; }

    let surface = parent.base + (group.y / 2u) * parent.extent.x + group.x / 2u;
    for (var slot = lane; slot < 64u; slot += LANES) {
        let pixel = origin + vec2<u32>((slot / 4u) % BIN_SIDE, slot / 16u);
        let pair = result(slot);
        let dst = (surface * 64u + (pixel.y % TILE) * TILE + pixel.x % TILE) * 4u + slot % 4u;
        let depth = (pixel.y * draw.size.x + pixel.x) * 4u + slot % 4u;
        var priority = 0u;
        if pair.y != 0u && pair.x >= opaque[depth] { priority = pair.y; }
        keys[dst] = surface_key(parent, pair.x, priority);
    }
}
