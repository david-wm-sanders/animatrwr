// Verify every producer before invoking the real ordered resolver.
// The two expected textures are *only* read here, after regenerating.
@group(0) @binding(0) var<storage,read> input_words: array<u32>;
@group(0) @binding(1) var<storage,read> opaque_samples: array<u32>;
@group(0) @binding(2) var<storage,read> raw: array<vec2u>;
@group(0) @binding(3) var<storage,read> saved: array<vec2u>;
@group(0) @binding(4) var<storage,read> rank: u32;
@group(0) @binding(5) var<storage,read_write> errors: array<atomic<u32>>;

// Only the original small oracle owns the dense comparison buffers.
fn view_size() -> vec2u { return vec2u(256u); }

fn wall_at(id: vec3u) -> u32 {
    return opaque_samples[(id.y*256u+id.x)*4u+id.z];
}

// Force every cloud into the slot in turn, independently of directory
// order. The mixed draw separately exercises the real choice and misses.
fn select_cloud(id: vec3u) -> Cloud { return cloud_at(rank); }

@compute @workgroup_size(8,8)
fn compare_samples(@builtin(global_invocation_id) id: vec3u) {
    prepare_workgroup(id);
    let cell = id.xy/8u;
    let i = ((cell.y*32u+cell.x)*64u+(id.y%8u)*8u+id.x%8u)*4u+id.z;
    let row = cloud_at(rank);
    let hit = centre_hit(row,id);
    let original = vec2u(select(bitcast<u32>(-1.),hit.z,hit.owner!=0u),hit.owner);
    if any(original != raw[i]) { atomicAdd(&errors[0],1u); }
    let result = standard(row,id,hit);
    if result.x != saved[i].x { atomicAdd(&errors[1],1u); }
    if result.y != saved[i].y { atomicAdd(&errors[2],1u); }
    if hit.owner != 0u && hit.rgba >> 24u == 0u { atomicAdd(&errors[3],1u); }
}
