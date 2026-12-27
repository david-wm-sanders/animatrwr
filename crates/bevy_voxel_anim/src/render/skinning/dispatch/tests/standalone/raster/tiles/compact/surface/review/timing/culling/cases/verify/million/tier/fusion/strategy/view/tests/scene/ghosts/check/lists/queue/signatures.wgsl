// In the synthetic cursor every five consecutive draw ranks share depth.
// Verify the number and order of colour fetches even when the stack overflows.
@compute @workgroup_size(LANES)
fn signature_probe(@builtin(workgroup_id) id: vec3u,
                   @builtin(local_invocation_index) local: u32,
                   @builtin(subgroup_invocation_id) lane: u32,
                   @builtin(subgroup_size) width: u32) {
    let result = replay_wave(begin_sample(id, 0u), local, lane, width);
    if local == 0u {
        let base = 2u * (id.x * 2u + id.y);
        output[base] = vec2u(width, visits);
        output[base + 1u] = vec2u(shaded, signature);
    }
}
