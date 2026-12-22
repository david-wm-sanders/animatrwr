// Original 32-byte linked node. The sort only needs depth, key and next.
// Fetch premultiplied colour when the selected fragment is blended.
struct MeshNode {
    rgba: vec4f,
    depth: f32,
    key: u32,
    next: u32,
    pad: u32,
}
@group(0) @binding(7) var<storage, read> fragments: array<MeshNode>;
const HEADS_PER_PIXEL = 4u;
fn mesh_meta(i: u32, lane: u32) -> MeshNode { return fragments[i]; }
fn mesh_colour(i: u32) -> vec4f { return fragments[i].rgba; }
fn mesh_capacity() -> u32 { return arrayLength(&fragments); }
