// Keep the sample order within each row-major pixel. Owner zero is empty.
struct Sample {
    owner: u32,
    depth: f32,
}
@group(0) @binding(0) var owners: texture_multisampled_2d<u32>;
@group(0) @binding(1) var depths: texture_depth_multisampled_2d;
@group(0) @binding(2) var<storage, read_write> pixels: array<array<Sample, 4>>;

@compute @workgroup_size(8, 8)
fn read_samples(@builtin(global_invocation_id) pos: vec3<u32>) {
    let size = textureDimensions(owners);
    if any(pos.xy >= size) { return; }
    let p = vec2<i32>(pos.xy);
    for (var lane = 0; lane < 4; lane++) {
        pixels[pos.y * size.x + pos.x][lane] = Sample(
            textureLoad(owners, p, lane).x, textureLoad(depths, p, lane)
        );
    }
}
