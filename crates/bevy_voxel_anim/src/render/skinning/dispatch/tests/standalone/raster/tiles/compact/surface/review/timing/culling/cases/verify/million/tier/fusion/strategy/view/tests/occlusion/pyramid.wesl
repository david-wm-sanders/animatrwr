// Stage 9.5 A/B. The snapshot still feeds the exact per-sample test.
// Compute this workgroup's cell before those depths leave the registers.
struct Rect { origin: vec2<u32>, size: vec2<u32> }
@group(0) @binding(0) var<uniform> rect: Rect;
@if(SINGLE)
@group(0) @binding(5) var single_depth: texture_depth_2d;
@if(!SINGLE)
@group(0) @binding(3) var scene: texture_depth_multisampled_2d;
@group(0) @binding(4) var<storage,read_write> opaque: array<vec4<u32>>;
@group(0) @binding(6) var<storage,read_write> fine: array<u32>;

@if(!WAVES) var<workgroup> minima: array<u32,64>;
@if(WAVES) var<workgroup> combined: atomic<u32>;

@compute @workgroup_size(8,8)
fn snapshot_fine(@builtin(global_invocation_id) p: vec3<u32>,
                 @builtin(local_invocation_index) i: u32,
                 @builtin(workgroup_id) tile: vec3<u32>) {
    // Ignore out-of-view lanes. A clear sample inside the view must
    // instead contribute zero, preventing rejection through a hole.
    var z = 0xffffffffu;
    if all(p.xy < rect.size) {
        let xy = vec2<i32>(rect.origin + p.xy);
        @if(SINGLE) let depths = vec4<u32>(bitcast<u32>(textureLoad(single_depth, xy, 0)));
        @if(!SINGLE) let depths = bitcast<vec4<u32>>(vec4<f32>(
            textureLoad(scene, xy, 0), textureLoad(scene, xy, 1),
            textureLoad(scene, xy, 2), textureLoad(scene, xy, 3)));
        opaque[p.y * rect.size.x + p.x] = depths;
        z = min(min(depths.x,depths.y),min(depths.z,depths.w));
    }
    let cell = tile.y * ((rect.size.x + 7u) / 8u) + tile.x;
    @if(!WAVES) {
        minima[i] = z;
        for (var step = 32u; step > 0u; step >>= 1u) {
            workgroupBarrier();
            if i < step { minima[i] = min(minima[i],minima[i + step]); }
        }
        if i == 0u { fine[cell] = minima[0]; }
    }
    @if(WAVES) {
        // One elected writer per subgroup. Complementing the bits lets
        // zero-initialised workgroup memory act as the identity for min.
        let minimum = subgroupMin(z);
        if subgroupBroadcastFirst(i) == i { atomicMax(&combined, ~minimum); }
        workgroupBarrier();
        if i == 0u { fine[cell] = ~atomicLoad(&combined); }
    }
}
