// GPU-built mixed lists. The CPU scissor identifies a physical tile by
// firstVertex. Keep firstInstance zero for devices without that feature.
@group(0) @binding(6) var<storage, read> addresses: array<vec4u>;
@group(0) @binding(7) var<storage, read> bounded_ids: array<u32>;
@group(0) @binding(8) var<storage, read> exact_ids: array<u32>;

@vertex
fn queued_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Vertex {
    let address = addresses[v / 3u];
    let index = address.y + i;
    var rank: u32;
    if address.z == 0u {
        rank = bounded_ids[index];
    } else {
        rank = exact_ids[index];
    }
    // Cloud reservations schedule resolve but have no hardware geometry.
    if rank == 0xffffffffu {
        return Vertex(vec4f(0., 0., 0., 1.), 0u, vec2f(0., 1.), address.x);
    }
    let clip = triangles[rank].clip[v % 3u];
    return Vertex(clip, rank, clip.zw, address.x);
}

// One draw per batch. The first vertex encodes the batch number, while
// instance_index preserves the triangle rank used to break exact depth ties.
@fragment
fn capture_batch(input: Vertex, @builtin(front_facing) front: bool, @builtin(sample_index) lane: u32) {
    let pixel = vec2u(input.position.xy);
    let xy = pixel / 16u;
    let columns = (textureDimensions(opaque).x + 15u) / 16u;
    let address = addresses[xy.y * columns + xy.x];
    // Empty mappings are invalidated by the packer. Never alias a previous
    // batch's heads. A mismatch rejects the whole overlay before blending.
    if address.w != input.slot + 1u || address.x >= ORIGIN_SLOTS ||
       any(tile.origins[address.x] != xy * 16u) {
        atomicStore(&tile.failed, 1u);
        return;
    }
    let local = pixel % 16u;
    let head = address.x * 1024u + (local.y * 16u + local.x) * 4u + lane;
    store_sample(input, front, lane, head);
}
