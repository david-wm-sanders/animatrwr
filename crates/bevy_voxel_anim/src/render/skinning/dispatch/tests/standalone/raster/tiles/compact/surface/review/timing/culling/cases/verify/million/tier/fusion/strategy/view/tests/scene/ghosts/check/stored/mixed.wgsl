// Reserve the entire instance rank range before mesh triangle IDs.
// Using the number of occupants in this tile would collide on sparse tiles.
fn next_key(c: ptr<function, Cursor>) -> Key {
    let k = next_cloud(c);
    if k.depth >= 0. { return k; }
    let link = (*c).link;
    if link == 0u { return NO_KEY; }
    (*c).link = pool[link - 1u].next;
    return mesh_key(link, directory[0]);
}

fn colour(k: Key) -> vec4f {
    if k.draw < directory[0] { return faded(k); }
    return pool[k.address].rgba;
}
