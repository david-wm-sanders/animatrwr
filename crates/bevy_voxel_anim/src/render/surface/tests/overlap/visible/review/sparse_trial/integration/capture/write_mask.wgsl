// One invocation can cover any subset of the four lanes of one primitive.
// Test opaque depth per lane before publishing a link. This entry is only
// exact for constant fragment colour and depth across the covered samples.
@group(0) @binding(7) var<storage, read_write> masked: array<MaskRecord>;

@fragment
fn collect_mask(f: Fragment, @builtin(sample_mask) coverage: u32) {
    let pixel = vec2u(f.position.xy);
    let size = textureDimensions(opaque);
    var mask = coverage & 15u;
    for (var lane = 0u; lane < 4u; lane++) {
        if !visible(f, lane) { mask &= ~(1u << lane); }
    }
    if mask == 0u { discard; }

    if MARK_TILES {
        let tile = (pixel.y / 8u) * ((size.x + 7u) / 8u) + pixel.x / 8u;
        atomicStore(&lists.heads[size.x * size.y + tile], 0x80000000u);
    }
    let i = atomicAdd(&lists.attempted, 1u);
    if i >= arrayLength(&masked) { return; }
    let next = atomicExchange(&lists.heads[pixel.y * size.x + pixel.x], i + 1u);
    masked[i] = encode_mask(MaskNode(f.colour, f.depth, f.key, next, mask));
}
