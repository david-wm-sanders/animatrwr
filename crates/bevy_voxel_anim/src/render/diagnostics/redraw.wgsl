// Compare two hardware draws after both finish. Both read the original
// posed centres. Only the second follows a compact remap and indirect args.
// Compare every sample, then the actual hardware resolve, including background.
@group(0) @binding(0) var full_ids: texture_multisampled_2d<u32>;
@group(0) @binding(1) var full_depth: texture_depth_multisampled_2d;
@group(0) @binding(2) var full_color: texture_multisampled_2d<f32>;
@group(0) @binding(3) var compact_ids: texture_multisampled_2d<u32>;
@group(0) @binding(4) var compact_depth: texture_depth_multisampled_2d;
@group(0) @binding(5) var compact_color: texture_multisampled_2d<f32>;
@group(0) @binding(6) var<storage, read_write> ledger: array<atomic<u32>>;
@group(0) @binding(7) var full_resolved: texture_2d<f32>;
@group(0) @binding(8) var compact_resolved: texture_2d<f32>;

@compute @workgroup_size(8, 8)
fn compare(@builtin(global_invocation_id) p: vec3<u32>) {
    if any(p.xy >= textureDimensions(full_ids)) { return; }
    let pixel = vec2<i32>(p.xy);
    var counts = vec4<u32>(0u);
    for (var lane = 0; lane < 4; lane++) {
        let id = textureLoad(full_ids, pixel, lane).x;
        counts.x += u32(id != 0u);
        counts.y += u32(id != textureLoad(compact_ids, pixel, lane).x);
        counts.z += u32(bitcast<u32>(textureLoad(full_depth, pixel, lane))
                     != bitcast<u32>(textureLoad(compact_depth, pixel, lane)));
        counts.w += u32(any(textureLoad(full_color, pixel, lane)
                        != textureLoad(compact_color, pixel, lane)));
    }
    // Load the single-sample sRGB targets without filtering. Count every
    // non-clear pixel, including black outlines with nonzero alpha.
    let rgba = textureLoad(full_resolved, pixel, 0);
    if any(rgba != vec4<f32>(0.0)) { atomicAdd(&ledger[526], 1u); }
    if any(rgba != textureLoad(compact_resolved, pixel, 0)) {
        atomicAdd(&ledger[527], 1u);
    }
    for (var i = 0u; i < 4u; i++) {
        if counts[i] != 0u {
            atomicAdd(&ledger[522u + i], counts[i]);
        }
    }
}
