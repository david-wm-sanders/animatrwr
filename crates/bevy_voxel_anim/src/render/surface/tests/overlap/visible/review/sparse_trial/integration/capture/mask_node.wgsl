const HEADS_PER_PIXEL = 1u;
struct MaskNode {
    rgba: vec4f,
    depth: f32,
    key: u32,
    next: u32,
    mask: u32,
}
