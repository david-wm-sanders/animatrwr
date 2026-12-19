// One thread per character slot and view. Slots may have holes. The first
// mask is shared by all views. The remaining masks are indexed by camera.
struct Bounds {
    sphere: vec4<f32>,
    axis_x: vec4<f32>,
    axis_y: vec4<f32>,
    axis_z: vec4<f32>,
}

@group(0) @binding(0) var<storage, read> bounds: array<Bounds>;
@group(0) @binding(1) var<storage, read> planes: array<vec4<f32>>;
// Header: slot count, words per view. Each view has its own eligibility bits.
@group(0) @binding(2) var<storage, read> candidates: array<u32>;
@group(0) @binding(3) var<storage, read_write> masks: array<atomic<u32>>;

fn intersects(b: Bounds, view: u32) -> bool {
    // Negative radius marks missing bounds or NoFrustumCulling.
    if b.sphere.w < 0.0 || all(planes[view * 5u] == vec4<f32>(0.0)) {
        return true;
    }
    // Bevy tests the four sides and near plane, excluding the far plane.
    for (var i = 0u; i < 5u; i += 1u) {
        let p = planes[view * 5u + i];
        let distance = dot(p, vec4<f32>(b.sphere.xyz, 1.0));
        if distance + b.sphere.w <= 0.0 {
            return false;
        }
        if b.axis_x.w > 0.0 {
            let extent = abs(dot(p.xyz, b.axis_x.xyz))
                       + abs(dot(p.xyz, b.axis_y.xyz))
                       + abs(dot(p.xyz, b.axis_z.xyz));
            if distance + extent <= 0.0 {
                return false;
            }
        }
    }
    return true;
}

@compute @workgroup_size(64)
fn visibility(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= candidates[0] {
        return;
    }
    let word = id.x >> 5u;
    let bit = 1u << (id.x & 31u);
    let stride = candidates[1];
    if (candidates[2u + id.y * stride + word] & bit) == 0u {
        return;
    }
    if intersects(bounds[id.x], id.y) {
        atomicOr(&masks[(id.y + 1u) * stride + word], bit);
        atomicOr(&masks[word], bit);
    }
}
