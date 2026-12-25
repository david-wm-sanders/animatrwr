
// Plan 38 6B. This entry point runs only for the final 1 px jump.
// Every lane loads its own column, including both slots per sample.
fn read_pair(q: vec2<u32>, sample: u32) -> vec2<u32> {
    if any(q >= params.size) { return vec2<u32>(EMPTY); }
    let base = address(q,sample)*2u;
    let first = src[base];
    if first == EMPTY { return vec2<u32>(EMPTY); }
    return vec2<u32>(first,src[base+1u]);
}

fn consider(a: ptr<function, Candidate>, b: ptr<function, Candidate>,
            pair: vec2<u32>, x: i32, y: i32) {
    if pair.x != EMPTY { offer_pair(a,b,rebase(pair.x,x,y,1u)); }
    if pair.y != EMPTY { offer_pair(a,b,rebase(pair.y,x,y,1u)); }
}

@compute @workgroup_size(16,16)
fn exchange_columns(@builtin(global_invocation_id) id: vec3<u32>,
                    @builtin(local_invocation_index) local: u32,
                    @builtin(subgroup_size) lanes: u32) {
    // The lane order may change between pipelines. Check both coordinates
    // using the flattened local index and an explicit row-edge guard.
    let rank = subgroupExclusiveAdd(1u);
    let full = subgroupAdd(1u) == lanes;
    let prev = subgroupShuffleUp(local,1u);
    let next = subgroupShuffleDown(local,1u);
    let left_ok = full && rank>0u && local%16u>0u && prev+1u==local;
    let right_ok = full && rank+1u<lanes && local%16u<15u && next==local+1u;
    var a = Candidate(EMPTY,1e9);
    var b = Candidate(EMPTY,1e9);
    for (var y=-1; y<=1; y++) {
        let q = id.xy + vec2<u32>(0u,bitcast<u32>(y));
        let centre = read_pair(q,id.z);
        var left = subgroupShuffleUp(centre,1u);
        var right = subgroupShuffleDown(centre,1u);
        if !left_ok { left = read_pair(q-vec2<u32>(1,0),id.z); }
        if !right_ok { right = read_pair(q+vec2<u32>(1,0),id.z); }
        // Preserve the original y, x, slot traversal for equal distances.
        consider(&a,&b,left,-1,y);
        consider(&a,&b,centre,0,y);
        consider(&a,&b,right,1,y);
    }
    // Padded lanes must execute the same collectives before leaving.
    if any(id.xy >= params.size) { return; }
    let base = address(id.xy,id.z)*2u;
    dst[base] = a.seed;
    dst[base+1u] = b.seed;
}
