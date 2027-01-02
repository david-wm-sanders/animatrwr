// Both paths produce a premultiplied overlay on transparent black. Preserve
// the scene underneath by masking each lane before hardware blending.
struct Screen {
    @builtin(position) pos: vec4f,
    @location(0) @interpolate(flat) lane: u32,
}
struct Layer {
    @builtin(sample_mask) mask: u32,
    @location(0) colour: vec4f,
}
@group(0) @binding(8) var<storage, read> overlay: array<vec2u>;

@vertex
fn screen(@builtin(vertex_index) i: u32, @builtin(instance_index) lane: u32) -> Screen {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Screen(vec4f(p * 2. - 1., 0., 1.), lane);
}

// Verification only. Distinct binary fractions make a lane swap, an early
// resolve or blending against the clear colour visible to the CPU oracle.
@fragment
fn scene_pattern(input: Screen) -> Layer {
    let xy = vec2u(input.pos.xy);
    let rgb = vec3u(xy.x % 8u, xy.y % 8u, input.lane * 2u);
    return Layer(1u << input.lane, vec4f(vec3f(rgb) / 8., 1.));
}

fn layer_at(input: Screen) -> Layer {
    let p = vec2u(input.pos.xy);
    let index = (p.y * textureDimensions(scene).x + p.x) * LANES + input.lane;
    let words = overlay[index];
    let rgba = vec4f(unpack2x16float(words.x), unpack2x16float(words.y));
    // Resolve rejects every lane after a producer overflow.
    if rgba.a < 0. { return Layer(0u, vec4f(0.)); }
    return Layer(1u << input.lane, rgba);
}

@fragment
fn blend_full(input: Screen) -> Layer {
    return layer_at(input);
}

@fragment
fn blend_tiles(input: Screen) -> Layer {
    let size = textureDimensions(scene);
    let xy = vec2u(input.pos.xy) / STORAGE_SIDE;
    let tile = xy.y * grid_size(size).x + xy.x;
    // A missing tile leaves stale storage. Never fetch that sample.
    if heads[mask_start(size) + tile] == 0u { return Layer(0u, vec4f(0.)); }
    return layer_at(input);
}

// Tile batches recycle the list heads. Keep only the conservative
// eight-pixel directory alive for the final sparse blend.
@fragment
fn blend_batch(input: Screen) -> Layer {
    let size = textureDimensions(scene);
    let xy = vec2u(input.pos.xy) / STORAGE_SIDE;
    let tile = xy.y * grid_size(size).x + xy.x;
    if heads[tile] == 0u { return Layer(0u, vec4f(0.)); }
    return layer_at(input);
}

// Verification only. Inspect all four lanes before hardware averaging.
@group(0) @binding(0) var blended: texture_multisampled_2d<f32>;
@compute @workgroup_size(8, 8)
fn inspect_blend(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(blended);
    if any(id.xy >= size) { return; }
    let rgba = textureLoad(blended, vec2i(id.xy), i32(id.z));
    let index = (id.y * size.x + id.x) * LANES + id.z;
    packed_output[index] = vec2u(pack2x16float(rgba.rg), pack2x16float(rgba.ba));
}
