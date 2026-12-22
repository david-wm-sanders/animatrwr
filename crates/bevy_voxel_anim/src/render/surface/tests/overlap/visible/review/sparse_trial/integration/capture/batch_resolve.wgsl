// The mesh pool is local to one tile. Cloud winners, opaque depth and
// the output use the original camera coordinates and sample indices.
@compute @workgroup_size(8, 8)
fn resolve_batch(@builtin(global_invocation_id) p: vec3u) {
    let id = vec3u(p.xy + vec2u(heads[1], heads[2]), p.z);
    if any(id.xy >= region.size) { return; }
    let offset = (p.y * BATCH_SIDE + p.x) * HEADS_PER_PIXEL;
    let link = heads[5u + offset + select(p.z, 0u, HEADS_PER_PIXEL == 1u)];
    let wall = textureLoad(scene, vec2i(id.xy), i32(id.z));
    var colour: vec4f;
    if NETWORK_KEYS == 0u {
        colour = merge_sample(id, MeshSpan(link, 0u), wall, heads[3]);
    } else {
        colour = merge_network(id, MeshSpan(link, 0u), wall, heads[3]);
    }
    let sample = (id.y * region.size.x + id.x) * 4u + id.z;
    packed_output[sample] = vec2u(pack2x16float(colour.rg), pack2x16float(colour.ba));
}

// Finish the rest of the view in one dispatch. The coarse CPU directory
// marks all tiles owned by a batch, including conservatively binned ones.
// Other tiles need only the cloud gather, never per-tile raster passes.
@compute @workgroup_size(8, 8)
fn finish_clouds(@builtin(global_invocation_id) id: vec3u) {
    let tile = (id.y / 8u) * (region.size.x / 8u) + id.x / 8u;
    let mask = heads[tile];
    if mask == 0u || (mask & MESH_TILE) != 0u { return; }
    let wall = textureLoad(scene, vec2i(id.xy), i32(id.z));
    let colour = merge_network(id, MeshSpan(0u, 0u), wall, mask);
    let sample = (id.y * region.size.x + id.x) * 4u + id.z;
    packed_output[sample] = vec2u(pack2x16float(colour.rg), pack2x16float(colour.ba));
}

// No tile is published until all tiles have finished. Overflow is sticky
// across scratch reuse. Match the reference's whole-image rejection sentinel.
// Use viewport coordinates so even 4K stays below the dispatch limit.
@compute @workgroup_size(8, 8)
fn validate_frame(@builtin(global_invocation_id) id: vec3u, @builtin(num_workgroups) groups: vec3u) {
    if heads[arrayLength(&heads) - 1u] != 0u || !inputs_fit() {
        let sample = (id.y * groups.x * 8u + id.x) * 4u + id.z;
        packed_output[sample] = vec2u(pack2x16float(vec2f(-1.)));
    }
}
