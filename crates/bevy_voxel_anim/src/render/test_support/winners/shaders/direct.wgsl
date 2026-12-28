// Uncached control for the mixed resolver, standalone draw and raw audit.
fn prepare_workgroup(id: vec3u) {}

fn centre_hit(row: Cloud, id: vec3u) -> Hit {
    return body(row, id);
}

fn neighbour_depth(row: Cloud, id: vec3u, xy: vec2u) -> u32 {
    return body(row, vec3u(xy, id.z)).z;
}
