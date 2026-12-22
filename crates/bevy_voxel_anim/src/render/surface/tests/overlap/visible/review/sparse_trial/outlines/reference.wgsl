// Read each native colour and depth lane before resolve. The wall lives
// in the original view and deliberately stays outside the reference draw.
@group(0) @binding(0) var colours: texture_multisampled_2d<f32>;
@group(0) @binding(1) var depths: texture_depth_multisampled_2d;
@group(0) @binding(2) var scene: texture_depth_multisampled_2d;
@group(0) @binding(3) var<storage, read_write> output: array<vec4<u32>>;

@compute @workgroup_size(8, 8)
fn read_reference(@builtin(global_invocation_id) pos: vec3<u32>) {
    let size = textureDimensions(depths);
    if any(pos.xy >= size) { return; }
    let p = vec2<i32>(pos.xy);
    for (var lane = 0; lane < 4; lane++) {
        let i = (pos.y * size.x + pos.x) * 4u + u32(lane);
        output[i] = vec4<u32>(
            pack4x8unorm(textureLoad(colours, p, lane)),
            bitcast<u32>(textureLoad(depths, p, lane)),
            bitcast<u32>(textureLoad(scene, p, lane)), 0u);
    }
}
