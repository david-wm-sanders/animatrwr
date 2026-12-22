// Capture uses the full viewport and a tile scissor. The CPU copies five
// words before each tile. lists.attempted holds the node capacity so
// the ordinary list walker can validate non-contiguous one-based links.
// The remaining header is origin.xy, cloud bits, primary slots per head.
// Then come links, per-head counts, spill cursor and a sticky frame error.
@group(0) @binding(7) var<storage, read_write> pool: array<MaskRecord>;

fn append_batch(f: Fragment, local: u32, mask: u32) {
    let primary = atomicLoad(&lists.heads[3]);
    let n = atomicAdd(&lists.heads[4u + HEAD_COUNT + local], 1u);
    var slot = local * primary + n;
    if n >= primary {
        // A busy sample can consume all remaining slots. An exhausted
        // shared pool invalidates even tiles that already finished.
        let excess = atomicAdd(&lists.heads[4u + 2u * HEAD_COUNT], 1u);
        slot = HEAD_COUNT * primary + excess;
        if slot >= arrayLength(&pool) {
            atomicStore(&lists.heads[5u + 2u * HEAD_COUNT], 1u);
            return;
        }
    }
    let link = atomicExchange(&lists.heads[4u + local], slot + 1u);
    pool[slot] = encode_mask(MaskNode(f.colour, f.depth, f.key, link, mask));
}

fn pixel_in_tile(f: Fragment) -> u32 {
    let origin = vec2u(atomicLoad(&lists.heads[0]), atomicLoad(&lists.heads[1]));
    let p = vec2u(f.position.xy) - origin;
    return p.y * BATCH_SIDE + p.x;
}

@fragment
fn capture_samples(f: Fragment, @builtin(sample_index) lane: u32) {
    if !visible(f, lane) { discard; }
    append_batch(f, pixel_in_tile(f) * 4u + lane, 1u << lane);
}

@fragment
fn capture_masks(f: Fragment, @builtin(sample_mask) coverage: u32) {
    var mask = coverage & 15u;
    for (var i = 0u; i < 4u; i++) {
        if !visible(f, i) { mask &= ~(1u << i); }
    }
    if mask == 0u { discard; }
    append_batch(f, pixel_in_tile(f), mask);
}
