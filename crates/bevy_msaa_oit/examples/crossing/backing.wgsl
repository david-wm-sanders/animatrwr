// A single RGBA value for all covered samples on this view.
@group(1) @binding(0) var<storage, read> backing: vec4f;

struct Cursor {
    link: u32,
    add_backing: bool,
}

fn begin_sample(id: vec3u, head: u32) -> Cursor {
    let clear = textureLoad(opaque, vec2i(id.xy), i32(id.z)) == 0.;
    return Cursor(head, head != 0u && clear);
}

fn next_key(cursor: ptr<function, Cursor>) -> Key {
    if (*cursor).add_backing {
        (*cursor).add_backing = false;
        return Key(0., 0u, 0u);
    }
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link - 1u].next;
    return mesh_key(link, 1u);
}

fn colour(key: Key) -> vec4f {
    if key.draw == 0u { return backing; }
    return pool[key.address].rgba;
}
