@group(1) @binding(2) var<storage,read> hits: array<vec2u>;

fn sample_cloud(r: Region, id: vec3u) -> vec2u {
    let child = id.xy / 8u;
    let offset = child - r.first;
    let slot = r.base + offset.y * (r.end.x - r.first.x) + offset.x;
    let local = id.xy % 8u;
    return hits[((slot * 64u + local.y * 8u + local.x) * 4u) + id.z];
}
