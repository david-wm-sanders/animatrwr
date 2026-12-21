// 7B. Each invocation reads the original depth and owner of every
// contributing cloud. Only the packed overlay is writable in this pass.
@group(0) @binding(13) var<storage, read> ordered_input: array<DepthOwner>;
@group(0) @binding(14) var<storage, read> second_page: array<vec2<u32>>;
override LOCAL_FOUR: bool = false;

struct Candidate {
    depth: f32,
    draw: u32,
    index: u32,
}
const NONE = Candidate(-1., END, END);

// Reverse Z. Later draws blend last at equal depth, exactly as in the
// linked control. Neither a tile reservation nor a point ID breaks ties.
fn earlier(a: Candidate, b: Candidate) -> bool {
    return a.depth < b.depth || (a.depth == b.depth && a.draw < b.draw);
}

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

fn blend_candidate(c: Candidate, back: vec4<f32>) -> vec4<f32> {
    let params = jobs[c.draw];
    let hit = ordered_input[c.index];
    if params.point_page == 0u { return compact_over(shade(params, hit), back); }
    let local = (hit.owner - 1u) >> 1u;
    return compact_over(shade_point(params, hit, second_page[params.point_offset + local]), back);
}

// On overflow start again with every draw. Select the first key strictly
// after the last one each time. Space is constant even for a deep stack.
fn select_all(id: vec3<u32>, wall: f32, span: vec2<u32>) -> vec4<f32> {
    var previous = NONE;
    var result = vec4<f32>(0.);
    for (var n = 0u; n < span.y - span.x; n++) {
        var pick = NONE;
        for (var i = span.x; i < span.y; i++) {
            let c = candidate_at(id, draw_at(i), wall);
            if c.draw != END && earlier(previous, c) && (pick.draw == END || earlier(c, pick)) {
                pick = c;
            }
        }
        if pick.draw == END { break; }
        result = blend_candidate(pick, result);
        previous = pick;
    }
    return result;
}

// The 7B control visits every job. For 6D both winner formats share
// the same screen tiles, independently of dense or sparse winner storage.
// Preserve the original draw index even on overflow and exact depth ties.
fn draw_at(i: u32) -> u32 {
    if TILE_SIDE > 1u { return directory[i]; }
    return i;
}

fn ordered_sample(id: vec3<u32>) -> vec4<f32> {
    var span = vec2<u32>(0u, arrayLength(&jobs));
    if TILE_SIDE > 1u {
        let tile = id.xy / TILE_SIDE;
        let columns = (textureDimensions(scene).x + TILE_SIDE - 1u) / TILE_SIDE;
        let t = tile.y * columns + tile.x;
        span = vec2<u32>(directory[t], directory[t + 1u]);
    }
    let wall = textureLoad(scene, vec2<i32>(id.xy), i32(id.z));
    var pair_a = NONE;
    var pair_b = NONE;
    var local: array<Candidate, 4>;
    var count = 0u;
    for (var i = span.x; i < span.y; i++) {
        let c = candidate_at(id, draw_at(i), wall);
        if c.draw == END { continue; }
        if count == 0u {
            pair_a = c;
        } else if count == 1u {
            pair_b = c;
            if earlier(c, pair_a) {
                pair_b = pair_a;
                pair_a = c;
            }
        } else {
            if !LOCAL_FOUR || count == 4u { return select_all(id, wall, span); }
            if count == 2u { local[0] = pair_a; local[1] = pair_b; }
            var j = count;
            while j > 0u {
                if !earlier(c, local[j - 1u]) { break; }
                local[j] = local[j - 1u];
                j--;
            }
            local[j] = c;
        }
        count++;
    }
    if count == 0u { return vec4<f32>(0.); }
    if count <= 2u {
        let back = blend_candidate(pair_a, vec4<f32>(0.));
        if count == 1u { return back; }
        return blend_candidate(pair_b, back);
    }
    var rgba = vec4<f32>(0.);
    for (var n = 0u; n < count; n++) {
        rgba = blend_candidate(local[n], rgba);
    }
    return rgba;
}

@compute @workgroup_size(8, 8)
fn compose_compact(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(scene);
    if any(id.xy >= size) { return; }
    let rgba = ordered_sample(id);
    let index = (id.y * size.x + id.x) * 4u + id.z;
    packed_output[index] = vec2<u32>(pack2x16float(rgba.rg), pack2x16float(rgba.ba));
}
