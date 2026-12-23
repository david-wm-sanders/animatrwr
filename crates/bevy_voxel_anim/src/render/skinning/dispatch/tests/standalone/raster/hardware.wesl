// Read each hardware sample directly. Resolving the attachment first
// would lose disagreements along edges and between overlapping points.
@if(MSAA)
@group(0) @binding(1) var ids: texture_multisampled_2d<u32>;
@if(!MSAA)
@group(0) @binding(1) var ids: texture_2d<u32>;
@group(0) @binding(2) var<storage, read_write> samples: array<u32>;

@compute @workgroup_size(8, 8)
fn read_ids(@builtin(global_invocation_id) thread: vec3<u32>) {
    let size = textureDimensions(ids);
    if any(thread.xy >= size) { return; }
    let pixel = thread.y * size.x + thread.x;
    @if(MSAA) {
        for (var lane = 0u; lane < 4u; lane++) {
            samples[pixel * 4u + lane] = textureLoad(ids, thread.xy, lane).x;
        }
    }
    @if(!MSAA) {
        samples[pixel] = textureLoad(ids, thread.xy, 0).x;
    }
}
