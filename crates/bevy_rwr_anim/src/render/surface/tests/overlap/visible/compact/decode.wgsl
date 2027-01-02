// Shared by the Stage 4 reference and the standalone OIT trial.
// The caller supplies the point, centre, job, slot and winner bindings,
// STORAGE_SIDE and the billboard palette. Addresses count samples.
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

const END: u32 = 0xffffffffu;

fn address(rect: Rect, local: vec2<u32>, lane: u32) -> u32 {
    return rect.base + 4u * (local.y * (rect.bounds.z - rect.bounds.x) + local.x) + lane;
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

const LANES: u32 = 4u;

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

struct Candidate {
    depth: f32,
    draw: u32,
    index: u32,
}
const NONE = Candidate(-1., END, END);

fn candidate_at(id: vec3<u32>, draw: u32, wall: f32) -> Candidate {
    let r = jobs[draw].rect;
    if any(id.xy < r.bounds.xy) || any(id.xy >= r.bounds.zw) { return NONE; }
    var index = address(r, id.xy - r.bounds.xy, id.z);
    if STORAGE_SIDE > 1u {
        let slot = slots[tile_entry(r, id.xy / STORAGE_SIDE)];
        if slot == END { return NONE; }
        index = tile_address(slot, id.xy, id.z);
    }
    let depth = ordered_input[index].depth;
    if depth < 0. || depth < wall { return NONE; }
    return Candidate(depth, draw, index);
}

// Keep full byte channels and every intermediate value rounded to f32
// before premultiplication. Compare positive float bits to prevent DX12
// from folding normalisation into the alpha multiply.
fn compact_over(w: Winner, back: vec4<f32>) -> vec4<f32> {
    let rgba = vec4<f32>(unpack4x8unorm(w.colour).rgb, 1.);
    let bounded = min(bitcast<vec4<u32>>(rgba), vec4<u32>(bitcast<u32>(1.)));
    return bitcast<vec4<f32>>(bounded) * w.alpha + back * (1. - w.alpha);
}
