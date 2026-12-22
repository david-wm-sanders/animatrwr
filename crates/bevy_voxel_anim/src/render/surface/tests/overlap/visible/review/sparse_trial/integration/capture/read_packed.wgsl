struct MeshMeta {
    depth: f32,
    key: u32,
    next: u32,
}
@group(0) @binding(7) var<storage, read> fragments: array<u32>;
fn mesh_capacity() -> u32 { return record_count(arrayLength(&fragments)); }
const HEADS_PER_PIXEL = 4u;
fn mesh_meta(i: u32, lane: u32) -> MeshMeta {
    let p = meta_start(i);
    return MeshMeta(bitcast<f32>(fragments[p]), fragments[p+1u], fragments[p+2u]);
}
fn mesh_colour(i: u32) -> vec4f {
    let p = colour_start(i, mesh_capacity());
    if HALF_COLOUR {
        return vec4f(unpack2x16float(fragments[p]), unpack2x16float(fragments[p+1u]));
    }
    return unpack4x8unorm(fragments[p]);
}
