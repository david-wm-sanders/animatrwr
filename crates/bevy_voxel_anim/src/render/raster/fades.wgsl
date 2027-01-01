// Each row is one independent actor, in stable main-entity order. Save a
// rectangle of whole 8x8 tiles, retaining all four MSAA lanes.
struct Surface {
    lo: vec2u,
    hi: vec2u,
    first: u32,
    opacity: f32,
}
@group(1) @binding(0) var<storage, read> hits: array<vec2u>;
@group(1) @binding(1) var<storage, read> actors: array<Surface>;

fn surface_key(id: vec3u, draw: u32) -> Key {
    let actor = actors[draw];
    if any(id.xy < actor.lo) || any(id.xy >= actor.hi) { return NO_KEY; }
    let stride = (actor.hi.x + 7u) / 8u - actor.lo.x / 8u;
    let tile = (id.y / 8u - actor.lo.y / 8u) * stride + id.x / 8u - actor.lo.x / 8u;
    let index = (tile * 64u + id.y % 8u * 8u + id.x % 8u) * 4u + id.z;
    let hit = hits[actor.first + index];
    let depth = bitcast<f32>(hit.x);
    if hit.y == 0u || depth < textureLoad(opaque, vec2i(id.xy), i32(id.z)) {
        return NO_KEY;
    }
    // For a voxel the colour fits directly in the address word.
    return Key(depth, draw, hit.y);
}

fn surface_colour(key: Key) -> vec4f {
    if key.depth < 0. { return vec4f(0.); }
    let rgba = unpack4x8unorm(key.address);
    let alpha = rgba.a * actors[key.draw].opacity;
    return vec4f(rgba.rgb * alpha, alpha);
}

// The compositor replays this stream when a sample overflows its sort window.
// Mesh primitive ranks follow all actors, even when some miss this sample.
struct Cursor {
    sample_id: vec3u,
    actor: u32,
    link: u32,
    remaining: u32,
}

fn begin_sample(id: vec3u, head: u32) -> Cursor {
    return Cursor(id, 0u, head, 0u);
}

fn next_key(cursor: ptr<function, Cursor>) -> Key {
    // Replay starts from a fresh copy of the same cursor. Never renumber
    // the sparse actors: their original indices also settle depth ties.
    while (*cursor).remaining != 0u {
        let bits = (*cursor).remaining;
        (*cursor).remaining = bits & (bits - 1u);
        let hit = surface_key((*cursor).sample_id, firstTrailingBit(bits));
        if hit.depth >= 0. { return hit; }
    }
    while (*cursor).actor < arrayLength(&actors) {
        let key = surface_key((*cursor).sample_id, (*cursor).actor);
        (*cursor).actor++;
        if key.depth >= 0. { return key; }
    }
    return next_mesh(cursor);
}

fn colour(key: Key) -> vec4f {
    if key.draw < arrayLength(&actors) { return surface_colour(key); }
    return mesh_colour(key);
}

// Voxel-only views need neither a mesh pool nor a compute dispatch.
// Use the same eight-key sort and exact replay as the mixed path.
// The pair shortcut avoids a second scan on the common overlap.
struct RegionVertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) mask: u32,
}
@vertex
fn region_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) mask: u32) -> RegionVertex {
    let p = array(vec2f(-1.,-1.), vec2f(3.,-1.), vec2f(-1.,3.));
    return RegionVertex(vec4f(p[v], 0., 1.), mask);
}

@fragment
fn standalone(input: RegionVertex, @builtin(sample_index) lane: u32) -> @location(0) vec4f {
    let id = vec3u(vec2u(input.position.xy), lane);
    let count = arrayLength(&actors);
    let bits = input.mask;
    let members = select(count, countOneBits(bits), bits != 0u);
    if members == 1u { return surface_colour(surface_key(id, select(0u, firstTrailingBit(bits), bits != 0u))); }
    if members == 2u {
        let a = surface_key(id, select(0u, firstTrailingBit(bits), bits != 0u));
        let b = surface_key(id, select(1u, firstLeadingBit(bits), bits != 0u));
        if before(a, b) { return over(surface_colour(b), surface_colour(a)); }
        return over(surface_colour(a), surface_colour(b));
    }
    // For a subset, start the linear cursor at its end. Mixed meshes
    // always use begin_sample, so their links and global ranks are unchanged.
    return ordered(Cursor(id, select(0u, count, bits != 0u), 0u, bits));
}
