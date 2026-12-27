// Plan 25, 9.4. Two independent Stage 8 streams, each with its own
// one-based 8x8 tile directory. The pixel and lane are viewport-local.
// Each page already contains one winner per sample, including contours.
@group(1) @binding(0) var<storage,read> heads_a: array<u32>;
@group(1) @binding(1) var<storage,read> hits_a: array<vec2u>;
@group(1) @binding(2) var<storage,read> heads_b: array<u32>;
@group(1) @binding(3) var<storage,read> hits_b: array<vec2u>;

fn cloud(id: vec3u, draw: u32) -> Key {
    let tile = id.xy / 8u;
    let slot = tile.y * ((textureDimensions(opaque).x + 7u) / 8u) + tile.x;
    let head = select(heads_a[slot], heads_b[slot], draw == 1u);
    if head == 0u { return NO_KEY; }
    let local = id.xy % 8u;
    let i = ((head-1u)*64u + local.y*8u + local.x)*4u + id.z;
    var hit: vec2u;
    if draw == 0u { hit = hits_a[i]; } else { hit = hits_b[i]; }
    let depth = bitcast<f32>(hit.x);
    if hit.y == 0u || depth < textureLoad(opaque, vec2i(id.xy), i32(id.z)) {
        return NO_KEY;
    }
    // Reuse the address word for the packed colour. No extra buffer needed.
    return Key(depth,draw,hit.y);
}

// The fixtures have opaque source colours. Apply uniform half opacity once
// to every covered body or ink sample, as in the 9.3 control.
fn ghost_colour(key: Key) -> vec4f {
    if key.depth < 0. { return vec4f(0.); }
    return vec4f(unpack4x8unorm(key.address).rgb,1.) * 0.5;
}

// Replayable Plan 37 cursor. Equal depths sort cloud A, cloud B, then
// the mesh primitives, irrespective of their arrival order.
struct Cursor {
    id: vec3u,
    draw: u32,
    link: u32,
}
fn begin_sample(id: vec3u, head: u32) -> Cursor {
    return Cursor(id,0u,head);
}
fn next_key(cursor: ptr<function,Cursor>) -> Key {
    while (*cursor).draw < 2u {
        let key = cloud((*cursor).id,(*cursor).draw);
        (*cursor).draw++;
        if key.depth >= 0. { return key; }
    }
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link-1u].next;
    return mesh_key(link,2u);
}
fn colour(key: Key) -> vec4f {
    if key.draw < 2u { return ghost_colour(key); }
    return pool[key.address].rgba;
}

// No participating mesh. Blend the two surfaces directly without a list
// or a dummy triangle. Preserve the same depth tie and coverage rules.
@fragment
fn pair(@builtin(position) p: vec4f, @builtin(sample_index) lane: u32) -> @location(0) vec4f {
    let id = vec3u(vec2u(p.xy), lane);
    let a = cloud(id,0u);
    let b = cloud(id,1u);
    if before(b,a) { return over(ghost_colour(a),ghost_colour(b)); }
    return over(ghost_colour(b),ghost_colour(a));
}
