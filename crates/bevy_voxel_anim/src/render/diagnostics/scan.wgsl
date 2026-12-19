// 2 of 3 — Read the hardware winners from owners.wesl before MSAA resolve.
// A pixel can contain a sleeve, its outline and the background in different
// lanes. A single resolved value would lose those separate owners.
//
// Keep two views of the same result. project.wgsl compares individual sample
// IDs, while the CPU uses the wins bitset to count distinct visible voxels.
@group(0) @binding(0) var ids: texture_multisampled_2d<u32>;
@group(0) @binding(1) var<storage, read_write> wins: array<atomic<u32>>;
@group(0) @binding(2) var<storage, read_write> samples: array<u32>;
@group(0) @binding(3) var zref: texture_depth_multisampled_2d;
@group(0) @binding(4) var<storage, read_write> depth_bits: array<u32>;

@compute @workgroup_size(8, 8)
fn scan(@builtin(global_invocation_id) p: vec3<u32>) {
    // One invocation per pixel. The last 8×8 group may extend past the image.
    let size = textureDimensions(ids);
    if any(p.xy >= size) { return; }
    for (var i = 0u; i < 4u; i++) {
        let id = textureLoad(ids, vec2<i32>(p.xy), i32(i)).x;
        // Match the row-major order in project.wgsl, with four lanes per pixel.
        // Keep empty lanes too, so a changed silhouette can be detected.
        let sample = (p.y * size.x + p.x) * 4u + i;
        samples[sample] = id;
        // Preserve the float bits for Frame::prediction in mod.rs. Subtracting
        // two non-negative depth bit patterns measures their gap in float steps.
        depth_bits[sample] = bitcast<u32>(textureLoad(zref, vec2<i32>(p.xy), i32(i)));

        // Zero is background. Use the same paired words as covered in owners.wesl.
        // A point that was covered but won no sample on either layer was hidden.
        // A point with no coverage at all may simply have fallen between samples.
        if id != 0u {
            let item = id - 1u;
            let word = (item >> 6u) * 2u + (item & 1u);
            atomicOr(&wins[word], 1u << ((item >> 1u) & 31u));
        }
    }
}
