// Hardware has already resolved self-occlusion,
// including a transparent front point hiding the rest of its own cloud.
// Save each winner before reusing the atlas for the next page.
struct Rect {
    bounds: vec4<u32>, // half-open screen rectangle
    origin: vec2<u32>,
    base: u32,         // first sample in the view-wide scratch buffer
    tile_base: u32,    // first screen-tile entry for this instance (sparse only)
}
struct Params {
    rect: Rect,
    point_offset: u32,
    outline: u32,
    flags: u32,
    opacity: f32,
    centre_start: u32,
    edge: f32,
    width: f32,
    point_page: u32, // used only by cross-page composition
}
struct Winner {
    depth: f32,
    colour: u32,
    alpha: f32,
    next: u32, // original owner until composition needs a link
}
// 7A stores the hardware depth and the original model-local point/layer.
// The instance comes from the job, never from the order of tile reservations.
struct DepthOwner {
    depth: f32,
    owner: u32,
}
@group(0) @binding(13) var<storage, read_write> compact_winners: array<DepthOwner>;
const END: u32 = 0xffffffffu;
@group(0) @binding(0) var owners: texture_multisampled_2d<u32>;
@group(0) @binding(1) var depths: texture_depth_multisampled_2d;
@group(0) @binding(2) var<storage, read> points: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read> centres: array<vec4<f32>>;
@group(0) @binding(4) var<uniform> single_job: Params;
@group(0) @binding(5) var<storage, read_write> winners: array<Winner>;
@group(0) @binding(9) var<storage, read> jobs: array<Params>;

fn address(rect: Rect, local: vec2<u32>, lane: u32) -> u32 {
    return rect.base + 4u * (local.y * (rect.bounds.z - rect.bounds.x) + local.x) + lane;
}

@compute @workgroup_size(8, 8)
fn gather(@builtin(global_invocation_id) id: vec3<u32>) {
    gather_sample(single_job, id);
}

// Each rectangle gets four Z slices, one per MSAA sample. XY covers the
// largest dimensions in the batch. Smaller jobs reject the extra lanes.
// The original draw's rect.base is independent of the job's position here.
@compute @workgroup_size(8, 8)
fn gather_batch(@builtin(global_invocation_id) id: vec3<u32>) {
    gather_sample(jobs[id.z / 4u], vec3<u32>(id.xy, id.z % 4u));
}

fn gather_sample(params: Params, id: vec3<u32>) {
    let rect = params.rect;
    if any(id.xy >= rect.bounds.zw - rect.bounds.xy) { return; }
    let p = vec2<i32>(rect.origin + id.xy);
    let index = address(rect, id.xy, id.z);
    let owner = textureLoad(owners, p, i32(id.z)).x;
    write_winner(params, p, id.z, index, owner);
}

fn write_winner(params: Params, p: vec2<i32>, lane: u32, index: u32, owner: u32) {
    // Negative depth marks an empty lane. Zero is valid reverse Z.
    if owner == 0u {
        winners[index].depth = -1.;
        return;
    }
    winners[index] = shade(params, DepthOwner(textureLoad(depths, p, i32(lane)), owner));
}

// Decode against the same draw's point page and posed range. The sampled
// hardware depth already includes the outline bias. Fades use the original Y.
fn shade(params: Params, hit: DepthOwner) -> Winner {
    if hit.depth < 0. || hit.owner == 0u { return Winner(-1., 0u, 0., 0u); }
    let local = (hit.owner - 1u) >> 1u;
    return shade_point(params, hit, points[params.point_offset + local]);
}

fn shade_point(params: Params, hit: DepthOwner, point: vec2<u32>) -> Winner {
    let owner = hit.owner;
    let local = (owner - 1u) >> 1u;
    let colour = point.y;
    let outline = ((owner - 1u) & 1u) != 0u;
    // Preserve the exact opacity cutoff. On DX12 multiplying by unpacked
    // 255 rounded the float immediately below 1 to 1 on the uniform path.
    var alpha = params.opacity;
    if (colour >> 24u) != 255u { alpha *= unpack4x8unorm(colour).a; }
    if outline && (params.outline >> 24u) != 255u {
        alpha *= unpack4x8unorm(params.outline).a;
    }
    if params.width > 0. {
        let y = centres[params.centre_start + local].y;
        alpha *= smoothstep(0., params.width, params.edge - y);
    }
    // Compare the original owner before sorting reuses its word as a link.
    var rgba = select(colour, params.outline, outline);
    if !outline && (params.flags & FLAG_BONE_COLOR) != 0u {
        rgba = pack4x8unorm(constraint_color(point.x >> 27u));
    }
    return Winner(hit.depth, rgba, alpha, owner);
}

// Each instance owns a contiguous directory of screen-aligned tiles. Slot
// zero in the directory counts reservations across all batches and pages.
// A storage tile is independent of the compositor's candidate lookup grid.
override STORAGE_SIDE: u32 = 1u;
const LANES: u32 = 4u;
@group(0) @binding(11) var<storage, read_write> reservations: array<atomic<u32>>;
@group(0) @binding(11) var<storage, read> slots: array<u32>;
var<workgroup> occupied: atomic<u32>;
var<workgroup> shared_slot: u32;

fn tile_entry(r: Rect, tile: vec2<u32>) -> u32 {
    let lo = r.bounds.xy / STORAGE_SIDE;
    let columns = (r.bounds.z - 1u) / STORAGE_SIDE - lo.x + 1u;
    return r.tile_base + (tile.y - lo.y) * columns + tile.x - lo.x;
}

fn tile_samples() -> u32 {
    return STORAGE_SIDE * STORAGE_SIDE * LANES;
}

fn tile_address(slot: u32, pixel: vec2<u32>, lane: u32) -> u32 {
    let local = pixel % STORAGE_SIDE;
    return slot * tile_samples() + (local.y * STORAGE_SIDE + local.x) * LANES + lane;
}

// One workgroup per (job, tile), one invocation per sample. Ignore padding
// from the largest job in a batch and pixels outside this instance's rect.
// Every invocation must reach both barriers, including padded lanes.
struct TileHit {
    pixel: vec2<i32>,
    index: u32,
    owner: u32,
}
fn reserve_tile(group: vec3<u32>, local: vec3<u32>, capacity: u32) -> TileHit {
    let params = jobs[group.z];
    let r = params.rect;
    let tile = r.bounds.xy / STORAGE_SIDE + group.xy;
    let pixel = tile * STORAGE_SIDE + local.xy;
    let valid = all(pixel >= r.bounds.xy) && all(pixel < r.bounds.zw);
    var owner = 0u;
    if valid {
        owner = textureLoad(owners, vec2<i32>(pixel), i32(local.z)).x;
        if owner != 0u { atomicStore(&occupied, 1u); }
    }
    workgroupBarrier();
    if all(local == vec3<u32>(0u)) {
        shared_slot = END;
        if atomicLoad(&occupied) != 0u {
            let slot = atomicAdd(&reservations[0], 1u);
            if slot < capacity { shared_slot = slot; }
        }
        if all(tile * STORAGE_SIDE < r.bounds.zw) {
            atomicStore(&reservations[tile_entry(r, tile)], shared_slot);
        }
    }
    workgroupBarrier();
    var index = END;
    if valid && shared_slot != END {
        index = tile_address(shared_slot, pixel, local.z);
    }
    return TileHit(vec2<i32>(pixel), index, owner);
}

@compute @workgroup_size(STORAGE_SIDE, STORAGE_SIDE, 4)
fn gather_tiles(@builtin(workgroup_id) group: vec3<u32>,
                @builtin(local_invocation_id) local: vec3<u32>) {
    let hit = reserve_tile(group, local, arrayLength(&winners) / tile_samples());
    if hit.index != END {
        write_winner(jobs[group.z], hit.pixel, local.z, hit.index, hit.owner);
    }
}

fn save_hit(pixel: vec2<i32>, lane: u32, index: u32, owner: u32) {
    let depth = select(-1., textureLoad(depths, pixel, i32(lane)), owner != 0u);
    compact_winners[index] = DepthOwner(depth, owner);
}

@compute @workgroup_size(STORAGE_SIDE, STORAGE_SIDE, 4)
fn gather_compact_tiles(@builtin(workgroup_id) group: vec3<u32>,
                        @builtin(local_invocation_id) local: vec3<u32>) {
    let hit = reserve_tile(group, local, arrayLength(&compact_winners) / tile_samples());
    if hit.index != END {
        save_hit(hit.pixel, local.z, hit.index, hit.owner);
    }
}

@compute @workgroup_size(8, 8)
fn gather_compact(@builtin(global_invocation_id) id: vec3<u32>) {
    let r = jobs[id.z / 4u].rect;
    if any(id.xy >= r.bounds.zw - r.bounds.xy) { return; }
    let p = vec2<i32>(r.origin + id.xy);
    let lane = id.z % 4u;
    save_hit(p, lane, address(r, id.xy, lane), textureLoad(owners, p, i32(lane)).x);
}

// Small parity fixture only. Decode after all atlas pages have been reused.
// Write the dense control layout so the CPU can compare in original draw
// order. Stage 7B will consume the compact input directly during composition.
@compute @workgroup_size(8, 8)
fn decode_compact(@builtin(global_invocation_id) id: vec3<u32>) {
    let params = jobs[id.z / 4u];
    let r = params.rect;
    if any(id.xy >= r.bounds.zw - r.bounds.xy) { return; }
    let lane = id.z % 4u;
    let dst = address(r, id.xy, lane);
    var src = dst;
    if STORAGE_SIDE > 1u {
        let pixel = r.bounds.xy + id.xy;
        let slot = slots[tile_entry(r, pixel / STORAGE_SIDE)];
        if slot == END {
            winners[dst] = Winner(-1., 0u, 0., 0u);
            return;
        }
        src = tile_address(slot, pixel, lane);
    }
    winners[dst] = shade(params, compact_winners[src]);
}

// A single invocation owns all the links for one screen sample. Walk
// rectangles in opaque draw order and insert after equal depths. This keeps
// ties stable across runs and pages without a fixed limit on overlap.
@group(0) @binding(6) var scene: texture_depth_multisampled_2d;
@group(0) @binding(7) var<storage, read> rects: array<Rect>;
// The blend pass reads the final vector as four floats. Use integer words
// here so the audit counters retain their exact bits, even for small counts.
override VECTORS_PER_SAMPLE: u32 = 2u;
@group(0) @binding(8) var<storage, read_write> output: array<vec4<u32>>;
// Header words are absolute offsets into the same buffer. Empty tiles
// have identical adjacent offsets and still write a transparent result.
@group(0) @binding(10) var<storage, read> directory: array<u32>;
override TILE_SIDE: u32 = 1u; // 1 selects the full scan
override SHORTCUTS: bool = false;
override AUDIT: bool = true;

fn over(w: Winner, back: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(unpack4x8unorm(w.colour).rgb, 1.) * w.alpha + back * (1. - w.alpha);
}

struct Composite {
    counters: vec4<u32>,
    overlay: vec4<f32>,
}

fn compose_sample(id: vec3<u32>, size: vec2<u32>) -> Composite {
    // Reject the entire trial on overflow. The host checks the counter
    // before accepting any image or timing and can retry with a larger pool.
    if STORAGE_SIDE > 1u && slots[0] > arrayLength(&winners) / tile_samples() {
        return Composite(vec4<u32>(0u), vec4<f32>(0.));
    }
    let wall = textureLoad(scene, vec2<i32>(id.xy), i32(id.z));
    var head = END;
    var hits = 0u;
    var visible = 0u;
    var opaque = END;
    var start = 0u;
    var end = arrayLength(&rects);
    if TILE_SIDE > 1u {
        let tile = id.xy / TILE_SIDE;
        let columns = (size.x + TILE_SIDE - 1u) / TILE_SIDE;
        let t = tile.y * columns + tile.x;
        start = directory[t];
        end = directory[t + 1u];
    }
    for (var j = start; j < end; j++) {
        var i = j;
        if TILE_SIDE > 1u { i = directory[j]; }
        let r = rects[i];
        if any(id.xy < r.bounds.xy) || any(id.xy >= r.bounds.zw) { continue; }
        var index = address(r, id.xy - r.bounds.xy, id.z);
        if STORAGE_SIDE > 1u {
            let slot = slots[tile_entry(r, id.xy / STORAGE_SIDE)];
            if slot == END { continue; }
            index = tile_address(slot, id.xy, id.z);
        }
        let z = winners[index].depth;
        if z < 0. { continue; }
        hits++;
        if z < wall { continue; }
        visible++;
        // Scan every candidate. A later draw can be closer or win a tie.
        // Only an exactly opaque surface cuts off all work behind it.
        if SHORTCUTS {
            if winners[index].alpha == 1. {
                if opaque == END || z >= winners[opaque].depth { opaque = index; }
            }
            if visible == 1u {
                head = index;
                continue;
            }
            // Until a second contributor arrives, no list is needed.
            if visible == 2u { winners[head].next = END; }
        }
        var prev = END;
        var next = head;
        while next != END {
            if winners[next].depth > z { break; }
            prev = next;
            next = winners[next].next;
        }
        winners[index].next = next;
        if prev == END { head = index; }
        else { winners[prev].next = index; }
    }
    var result = vec4<f32>(0.);
    var blends = 0u;
    // Start the original far-to-near blend at the nearest opaque winner.
    // Keep every translucent layer in front, regardless of arrival order.
    if opaque != END { head = opaque; }
    if SHORTCUTS && visible == 1u {
        result = over(winners[head], result);
        blends = 1u;
    } else {
        while head != END {
            let w = winners[head];
            result = over(w, result);
            blends++;
            head = w.next;
        }
    }
    return Composite(vec4<u32>(hits, visible, blends, visible - blends), result);
}

@compute @workgroup_size(8, 8)
fn compose(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(scene);
    if any(id.xy >= size) { return; }
    let sample = compose_sample(id, size);
    let index = (id.y * size.x + id.x) * 4u + id.z;
    let base = index * VECTORS_PER_SAMPLE;
    if AUDIT {
        output[base] = sample.counters;
    }
    output[base + VECTORS_PER_SAMPLE - 1u] = bitcast<vec4<u32>>(sample.overlay);
}

// Only this entry point uses the 8-byte view of binding 8. Quantise after
// sorting and blending so rounding cannot affect the opaque cutoff.
@group(0) @binding(8) var<storage, read_write> packed_output: array<vec2<u32>>;
fn write_packed(id: vec3<u32>) {
    let size = textureDimensions(scene);
    if any(id.xy >= size) { return; }
    let rgba = compose_sample(id, size).overlay;
    let index = (id.y * size.x + id.x) * 4u + id.z;
    packed_output[index] = vec2<u32>(pack2x16float(rgba.rg), pack2x16float(rgba.ba));
}

@compute @workgroup_size(8, 8)
fn compose_packed(@builtin(global_invocation_id) id: vec3<u32>) {
    write_packed(id);
}

// The workgroup grid starts at the rounded-down blend bounds. Restore
// absolute screen pixels before any depth, tile or packed output lookup.
// The z coordinate still selects one of the four independent MSAA samples.
@group(0) @binding(12) var<uniform> screen_origin: vec2<u32>;
@compute @workgroup_size(8, 8)
fn compose_region(@builtin(global_invocation_id) local: vec3<u32>) {
    write_packed(vec3<u32>(screen_origin + local.xy, local.z));
}

// Dispatch B appends unique nonempty 16x16 screen tile IDs to the candidate
// directory. X selects a tile, Y selects one of its four 8x8 quadrants,
// and Z remains the MSAA lane. Partial edge tiles clip in write_packed.
@compute @workgroup_size(8, 8)
fn compose_listed(@builtin(workgroup_id) group: vec3<u32>,
                  @builtin(num_workgroups) count: vec3<u32>,
                  @builtin(local_invocation_id) local: vec3<u32>) {
    let tile = directory[arrayLength(&directory) - count.x + group.x];
    let columns = (textureDimensions(scene).x + TILE_SIDE - 1u) / TILE_SIDE;
    let origin = vec2<u32>(tile % columns, tile / columns) * TILE_SIDE;
    let quadrant = vec2<u32>(group.y % 2u, group.y / 2u);
    write_packed(vec3<u32>(origin + quadrant * 8u + local.xy, group.z));
}
