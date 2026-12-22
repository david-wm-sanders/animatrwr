// Same sample coverage, stable key and one-based links as append_node.
// This entry uses binding 7 instead of the reference pipeline's binding 4.
@group(0) @binding(7) var<storage, read_write> packed_nodes: array<u32>;
@fragment
fn collect_packed(f: Fragment, @builtin(sample_index) lane: u32) {
    if !visible(f, lane) { discard; }
    let pixel = vec2u(f.position.xy);
    let size = textureDimensions(opaque);
    if MARK_TILES {
        let tile = (pixel.y / 8u) * ((size.x + 7u) / 8u) + pixel.x / 8u;
        atomicStore(&lists.heads[size.x * size.y * 4u + tile], 0x80000000u);
    }
    let capacity = record_count(arrayLength(&packed_nodes));
    let i = atomicAdd(&lists.attempted, 1u);
    if i >= capacity { return; }
    let sample = (pixel.y * size.x + pixel.x) * 4u + lane;
    let p = meta_start(i);
    packed_nodes[p] = bitcast<u32>(f.depth);
    packed_nodes[p+1u] = f.key;
    packed_nodes[p+2u] = atomicExchange(&lists.heads[sample], i + 1u);
    let c = colour_start(i, capacity);
    if HALF_COLOUR {
        packed_nodes[c] = pack2x16float(f.colour.rg);
        packed_nodes[c+1u] = pack2x16float(f.colour.ba);
    } else {
        packed_nodes[c] = pack4x8unorm(f.colour);
    }
}
