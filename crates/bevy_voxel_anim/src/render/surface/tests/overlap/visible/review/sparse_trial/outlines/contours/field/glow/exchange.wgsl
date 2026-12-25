// Plan 38 6C. Only replace one tap pair. Padded threads must participate
// in every shuffle and contribute the same zero as an out-of-window read.
@compute @workgroup_size(16,16)
fn blur_x(@builtin(global_invocation_id) id: vec3<u32>,
          @builtin(local_invocation_index) local: u32,
          @builtin(subgroup_size) lanes: u32) {
    let centre = glow_read(id.xy,id.z);
    let rank = subgroupExclusiveAdd(1u);
    let full = subgroupAdd(1u) == lanes;
    let prev = subgroupShuffleUp(local,1u);
    let next = subgroupShuffleDown(local,1u);
    var left = subgroupShuffleUp(centre,1u);
    var right = subgroupShuffleDown(centre,1u);
    if any(id.xy >= window.extent) { return; }
    if !(full && rank>0u && local%16u>0u && prev+1u==local) {
        left = glow_read(id.xy-vec2<u32>(1,0),id.z);
    }
    if !(full && rank+1u<lanes && local%16u<15u && next==local+1u) {
        right = glow_read(id.xy+vec2<u32>(1,0),id.z);
    }
    dest[field_index(id.xy,id.z)] = bitcast<u32>(0.25*(left + 2.*centre + right));
}

@compute @workgroup_size(16,16)
fn blur_y(@builtin(global_invocation_id) id: vec3<u32>,
          @builtin(local_invocation_index) local: u32,
          @builtin(subgroup_size) lanes: u32) {
    let centre = glow_read(id.xy,id.z);
    let rank = subgroupExclusiveAdd(1u);
    let full = subgroupAdd(1u) == lanes;
    // A pair of rows has one vertical neighbour in the wave. Try XOR 2
    // for 2x2 blocks or XOR 16 for rows. The guess only affects hit rate.
    let first = subgroupBroadcastFirst(local);
    let third = subgroupShuffle(local,min(2u,lanes-1u));
    let peer = rank ^ select(16u,2u,third==first+16u);
    let source = min(peer,lanes-1u);
    let coord = subgroupShuffle(local,source);
    let weight = subgroupShuffle(centre,source);
    if any(id.xy >= window.extent) { return; }
    var top = weight;
    var bottom = weight;
    if !(full && peer<lanes && coord+16u==local) {
        top = glow_read(id.xy-vec2<u32>(0,1),id.z);
    }
    if !(full && peer<lanes && coord==local+16u) {
        bottom = glow_read(id.xy+vec2<u32>(0,1),id.z);
    }
    dest[field_index(id.xy,id.z)] = bitcast<u32>(0.25*(top + 2.*centre + bottom));
}
