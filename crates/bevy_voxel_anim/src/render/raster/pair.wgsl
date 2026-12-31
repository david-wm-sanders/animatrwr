// Independent Standard winners, kept in stable main-entity order. Both
// presentation paths read the same per-actor fade and per-sample coverage.
@group(1) @binding(0) var<storage, read> first_hits: array<vec2u>;
@group(1) @binding(1) var<storage, read> second_hits: array<vec2u>;
@group(1) @binding(2) var<uniform> first_opacity: f32;
@group(1) @binding(3) var<uniform> second_opacity: f32;

fn surface_key(id: vec3u, draw: u32) -> Key {
    // Full-target 8x8 tiles, four lanes per pixel, as in raster/camera.wesl.
    let stride = (textureDimensions(opaque).x + 7u) / 8u;
    let tile = id.y / 8u * stride + id.x / 8u;
    let index = (tile * 64u + id.y % 8u * 8u + id.x % 8u) * 4u + id.z;
    var hit: vec2u;
    if draw == 0u { hit = first_hits[index]; } else { hit = second_hits[index]; }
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
    let alpha = rgba.a * select(first_opacity, second_opacity, key.draw == 1u);
    return vec4f(rgba.rgb * alpha, alpha);
}

// The compositor replays this stream when a sample overflows its sort window.
// Mesh primitive ranks follow both actors, even when one misses this sample.
struct Cursor {
    sample_id: vec3u,
    actor: u32,
    link: u32,
}

fn begin_sample(id: vec3u, head: u32) -> Cursor {
    return Cursor(id, 0u, head);
}

fn next_key(cursor: ptr<function, Cursor>) -> Key {
    while (*cursor).actor < 2u {
        let key = surface_key((*cursor).sample_id, (*cursor).actor);
        (*cursor).actor++;
        if key.depth >= 0. { return key; }
    }
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link - 1u].next;
    return mesh_key(link, 2u);
}

fn colour(key: Key) -> vec4f {
    if key.draw < 2u { return surface_colour(key); }
    return pool[key.address].rgba;
}

// No mesh capture or intermediate overlay for a voxel-only camera.
@fragment
fn pair(@builtin(position) position: vec4f, @builtin(sample_index) lane: u32) -> @location(0) vec4f {
    let id = vec3u(vec2u(position.xy), lane);
    let a = surface_key(id, 0u);
    let b = surface_key(id, 1u);
    if before(a, b) { return over(surface_colour(b), surface_colour(a)); }
    return over(surface_colour(a), surface_colour(b));
}
