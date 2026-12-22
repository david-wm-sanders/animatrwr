// One invocation per occupied pixel location, one output word per lane.
// Reuse the real compact reader, including screen bounds and absent slots.
// The checksum keeps reads observable. This does not generate an outline.
override NEIGHBOURS: bool = false;

fn signature(id: vec3<u32>, draw: u32) -> u32 {
    let c = candidate_at(id, draw, 0.);
    if c.draw == END { return 0u; }
    return bitcast<u32>(c.depth) ^ ordered_input[c.index].owner;
}

@compute @workgroup_size(8, 8)
fn sample_neighbours(@builtin(workgroup_id) group: vec3<u32>,
                     @builtin(local_invocation_id) local: vec3<u32>) {
    let r = jobs[group.z].rect;
    let tile = r.bounds.xy / STORAGE_SIDE + group.xy;
    let pixel = tile * STORAGE_SIDE + local.xy;
    if any(pixel < r.bounds.xy) || any(pixel >= r.bounds.zw) { return; }
    let slot = slots[tile_entry(r, tile)];
    if slot == END { return; }
    var lanes = vec4<u32>(0u);
    for (var i = 0u; i < 4u; i++) {
        let id = vec3<u32>(pixel, i);
        var bits = signature(id, group.z);
        if NEIGHBOURS {
            // At x=0 or y=0 the wrapped coordinate fails candidate_at's bounds test.
            let dx = vec3<u32>(1u, 0u, 0u);
            let dy = vec3<u32>(0u, 1u, 0u);
            bits ^= signature(id + dx, group.z) ^ signature(id - dx, group.z);
            bits ^= signature(id + dy, group.z) ^ signature(id - dy, group.z);
        }
        lanes[i] = bits;
    }
    output[tile_address(slot, pixel, 0u) / 4u] = lanes;
}
