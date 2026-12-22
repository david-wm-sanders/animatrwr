// A sample is just a one-based mesh list. Pass the cursor by value to
// ordered() so exact replay always starts at the original head.
struct Cursor {
    link: u32,
}

fn begin_sample(id: vec3u, head: u32) -> Cursor {
    return Cursor(head);
}

fn next_key(cursor: ptr<function, Cursor>) -> Key {
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link - 1u].next;
    return mesh_key(link, 0u);
}

fn colour(key: Key) -> vec4f {
    return pool[key.address].rgba;
}
