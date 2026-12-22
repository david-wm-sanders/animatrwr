@group(0) @binding(7) var<storage, read> fragments: array<MaskRecord>;

// The sort still walks the whole chain. A negative depth never passes
// reverse-Z, so a missing lane consumes neither a sort key nor a blend.
fn mesh_meta(i: u32, lane: u32) -> MaskNode {
    var n = decode_mask(fragments[i]);
    if (n.mask & (1u << lane)) == 0u { n.depth = -1.; }
    return n;
}
fn mesh_colour(i: u32) -> vec4f { return decode_mask(fragments[i]).rgba; }
fn mesh_capacity() -> u32 { return arrayLength(&fragments); }
