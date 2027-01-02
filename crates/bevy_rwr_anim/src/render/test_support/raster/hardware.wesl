// Read each hardware sample directly. Resolving the attachment first
// would lose disagreements along edges and between overlapping points.
@if(MSAA)
@group(0) @binding(1) var ids: texture_multisampled_2d<u32>;
@if(!MSAA)
@group(0) @binding(1) var ids: texture_2d<u32>;
@group(0) @binding(2) var<storage, read_write> samples: array<vec2<u32>>;
@if(MSAA)
@group(0) @binding(3) var depths: texture_depth_multisampled_2d;
@if(!MSAA)
@group(0) @binding(3) var depths: texture_depth_2d;

@compute @workgroup_size(8, 8)
fn read_ids(@builtin(global_invocation_id) thread: vec3<u32>) {
    let size = textureDimensions(ids);
    if any(thread.xy >= size) { return; }
    let pixel = thread.y * size.x + thread.x;
    @if(MSAA) {
        for (var lane = 0u; lane < 4u; lane++) {
            samples[pixel * 4u + lane] = vec2<u32>(textureLoad(ids, thread.xy, lane).x, bitcast<u32>(textureLoad(depths, thread.xy, lane)));
        }
    }
    @if(!MSAA) {
        samples[pixel] = vec2<u32>(textureLoad(ids, thread.xy, 0).x, bitcast<u32>(textureLoad(depths, thread.xy, 0)));
    }
}
