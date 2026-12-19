// Scan individual samples. Resolving IDs would destroy ownership.
@group(0) @binding(0) var ids: texture_multisampled_2d<u32>;
@group(0) @binding(1) var<storage, read_write> wins: array<atomic<u32>>;
@group(0) @binding(2) var<storage, read_write> samples: array<u32>;
@group(0) @binding(3) var zref: texture_depth_multisampled_2d;
@group(0) @binding(4) var<storage, read_write> depth_bits: array<u32>;

@compute @workgroup_size(8, 8)
fn scan(@builtin(global_invocation_id) p: vec3<u32>) {
    let size = textureDimensions(ids);
    if any(p.xy >= size) { return; }
    for (var i = 0u; i < 4u; i++) {
        let id = textureLoad(ids, vec2<i32>(p.xy), i32(i)).x;
        let sample = (p.y * size.x + p.x) * 4u + i;
        samples[sample] = id;
        depth_bits[sample] = bitcast<u32>(textureLoad(zref, vec2<i32>(p.xy), i32(i)));
        if id != 0u {
            let item = id - 1u;
            let word = (item >> 6u) * 2u + (item & 1u);
            atomicOr(&wins[word], 1u << ((item >> 1u) & 31u));
        }
    }
}
