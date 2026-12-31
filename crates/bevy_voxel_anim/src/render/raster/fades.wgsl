// Each row is one independent actor, in stable main-entity order. Save a
// contiguous strip of whole 8x8 tile rows, retaining all four MSAA lanes.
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
    let stride = (textureDimensions(opaque).x + 7u) / 8u;
    let tile = (id.y / 8u - actor.lo.y / 8u) * stride + id.x / 8u;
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
}

fn begin_sample(id: vec3u, head: u32) -> Cursor {
    return Cursor(id, 0u, head);
}

fn next_key(cursor: ptr<function, Cursor>) -> Key {
    while (*cursor).actor < arrayLength(&actors) {
        let key = surface_key((*cursor).sample_id, (*cursor).actor);
        (*cursor).actor++;
        if key.depth >= 0. { return key; }
    }
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link - 1u].next;
    return mesh_key(link, arrayLength(&actors));
}

fn colour(key: Key) -> vec4f {
    if key.draw < arrayLength(&actors) { return surface_colour(key); }
    return pool[key.address].rgba;
}

// Voxel-only views need neither a mesh pool nor a compute dispatch.
// Select each successive key in exactly the same order as mesh replay.
// The pair shortcut avoids a second scan on the common overlap.
@fragment
fn standalone(@builtin(position) position: vec4f, @builtin(sample_index) lane: u32) -> @location(0) vec4f {
    let id = vec3u(vec2u(position.xy), lane);
    let count = arrayLength(&actors);
    if count == 2u {
        let a = surface_key(id, 0u);
        let b = surface_key(id, 1u);
        if before(a, b) { return over(surface_colour(b), surface_colour(a)); }
        return over(surface_colour(a), surface_colour(b));
    }
    var result = vec4f(0.);
    var last = NO_KEY;
    for (var layer = 0u; layer < count; layer++) {
        var pick = NO_KEY;
        for (var i = 0u; i < count; i++) {
            let key = surface_key(id, i);
            if before(last, key) && (pick.depth < 0. || before(key, pick)) { pick = key; }
        }
        if pick.depth < 0. { break; }
        result = over(surface_colour(pick), result);
        last = pick;
    }
    return result;
}
