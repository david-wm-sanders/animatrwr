// Plan 38 6A. Observe a 16x16 dispatch including workgroups at a clipped
// edge. Padded invocations participate in every shuffle. The candidate
// lane is only a guess, so verify its coordinate before using its value.
@group(0) @binding(0) var<storage, read_write> reports: array<vec4<u32>>;

@compute @workgroup_size(16,16)
fn probe(@builtin(global_invocation_id) id: vec3<u32>,
         @builtin(local_invocation_index) local: u32,
         @builtin(subgroup_size) width: u32) {
    // Naga disallows subgroup_invocation_id for 2D workgroups. A prefix
    // gives the lane index only in a fully participating wave.
    let lane = subgroupExclusiveAdd(1u);
    let full = subgroupAdd(1u) == width;
    let p = id.xy;
    let live = all(p < vec2<u32>(35,31));
    var possible = 0u;
    var hit_mask = 0u;
    // Also test the vertical partner chosen by the 6C blur. The original
    // +/-16 probe stays in the low bits for comparison with 6A.
    let first = subgroupBroadcastFirst(local);
    let third = subgroupShuffle(local,min(2u,width-1u));
    let peer = lane ^ select(16u,2u,third==first+16u);
    let partner = subgroupShuffle(p,min(peer,width-1u));
    let offsets = array<vec2<i32>, 4>(vec2<i32>(-1,0), vec2<i32>(1,0),
                                     vec2<i32>(0,-1), vec2<i32>(0,1));
    for (var i=0u; i<4u; i++) {
        let delta = offsets[i];
        let q = p + vec2<u32>(delta);
        let candidate = (lane + bitcast<u32>(delta.x + delta.y*16)) % width;
        let source = subgroupShuffle(p, candidate);
        if live && all(q < vec2<u32>(35,31)) {
            possible |= 1u << i;
            if full && all(source == q) { hit_mask |= 1u << i; }
            if full && i>=2u && peer<width && all(partner==q) {
                hit_mask |= 1u << (i+4u);
            }
        }
    }
    reports[p.y*48u+p.x] = vec4<u32>(subgroupBroadcastFirst(local),width,possible,hit_mask | (lane << 8u));
}
