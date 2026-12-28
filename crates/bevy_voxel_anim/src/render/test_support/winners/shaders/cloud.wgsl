@group(1) @binding(2) var<storage,read> input_words: array<u32>;

fn view_size() -> vec2u { return textureDimensions(opaque); }

fn wall_at(id: vec3u) -> u32 {
    return bitcast<u32>(textureLoad(opaque, vec2i(id.xy), i32(id.z)));
}

fn select_cloud(id: vec3u) -> Cloud {
    let child = id.xy / 8u;
    let cursor = begin_sample(id, 0u);
    // All 64 invocations see the same ordered directory. Pick the first
    // intersecting rectangle even if this pixel sees only background.
    for (var i = cursor.index; i < cursor.end; i++) {
        let r = regions[i];
        if any(child < r.first) || any(child >= r.end) { continue; }
        return cloud_at(r.rank);
    }
    return Cloud();
}

fn sample_cloud(r: Region, id: vec3u) -> vec2u {
    if TRACE_WORK { work.y++; }
    let row = cloud_at(r.rank);
    return standard(row, id, centre_hit(row, id));
}
