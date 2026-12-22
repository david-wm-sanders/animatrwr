// Five scalar words avoid vec2 alignment padding. The largest test binding
// (128 MiB) holds fewer than 2^23 nodes, well below the 28-bit link limit.
struct MaskRecord {
    depth: f32,
    key: u32,
    link_and_mask: u32,
    rg: u32,
    ba: u32,
}
fn encode_mask(n: MaskNode) -> MaskRecord {
    return MaskRecord(n.depth, n.key, n.next | (n.mask << 28u),
        pack2x16float(n.rgba.rg), pack2x16float(n.rgba.ba));
}
fn decode_mask(n: MaskRecord) -> MaskNode {
    return MaskNode(vec4f(unpack2x16float(n.rg), unpack2x16float(n.ba)),
        n.depth, n.key, n.link_and_mask & 0x0fffffffu, n.link_and_mask >> 28u);
}
