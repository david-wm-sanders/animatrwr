
// Plan 33, Stage 9C. Appended to owners.wgsl only for the fused trial.
// One workgroup owns a 16x16 output tile in a single MSAA lane. Each
// half of the local array holds the full 30x30 patch with K slots per pixel.
// The host specialises its length for the one- and two-owner pipelines.
var<workgroup> patch_words: array<u32, PATCH_WORDS>;

fn in_view(p: vec2<i32>) -> bool {
    return all(vec2<u32>(p) < params.size);
}

// The incoming patch already includes the border needed by this jump.
// Clipped intermediate pixels must stay empty or a seed could propagate
// outside the image and re-enter on a later jump.
fn local_jump(p: vec2<i32>, centre: u32, step: i32, source: u32) -> vec4<u32> {
    var seeds = vec4<u32>(EMPTY);
    if !in_view(p) { return seeds; }
    var scores = vec4<f32>(1e9);
    for (var y=-1; y<=1; y++) {
        for (var x=-1; x<=1; x++) {
            let q = u32(i32(centre) + (30*y + x)*step);
            for (var j=0u; j<K; j++) {
                let word = patch_words[source + q*K + j];
                if word == EMPTY { break; }
                let seed = rebase(word,x,y,u32(step));
                offer(&seeds,&scores,seed,score(seed,vec2<u32>(p)));
            }
        }
    }
    return seeds;
}

// The 4 px jump needs to produce only the 22x22 region used by the 2 px
// jump. That jump in turn leaves just an 18x18 input for the final pixel.
fn shrink(origin: vec2<i32>, thread: u32, edge: u32, step: i32,
          source: u32, dest: u32) {
    for (var i=thread; i<edge*edge; i+=256u) {
        let local = vec2<u32>(i%edge,i/edge) + (30u-edge)/2u;
        let centre = local.y*30u + local.x;
        let seeds = local_jump(origin+vec2<i32>(local),centre,step,source);
        for (var j=0u; j<K; j++) { patch_words[dest+centre*K+j] = seeds[j]; }
    }
}

@compute @workgroup_size(16,16)
fn fuse_late(@builtin(workgroup_id) group: vec3<u32>,
             @builtin(local_invocation_index) thread: u32,
             @builtin(global_invocation_id) id: vec3<u32>) {
    let origin = vec2<i32>(group.xy)*16 - 7;
    for (var i=thread; i<900u; i+=256u) {
        let p = origin + vec2<i32>(i32(i%30u),i32(i/30u));
        for (var j=0u; j<K; j++) {
            var seed = EMPTY;
            if in_view(p) { seed = src[address(vec2<u32>(p),id.z)*K+j]; }
            patch_words[i*K+j] = seed;
        }
    }
    workgroupBarrier();
    shrink(origin,thread,22u,4,0u,900u*K);
    workgroupBarrier();
    shrink(origin,thread,18u,2,900u*K,0u);
    workgroupBarrier();

    // All threads, even those in the clipped part of a tile, reached all
    // three barriers. The last jump can write directly to global storage.
    if any(id.xy >= params.size) { return; }
    let centre = (7u + thread/16u)*30u + 7u + thread%16u;
    let seeds = local_jump(vec2<i32>(id.xy),centre,1,0u);
    let base = address(id.xy,id.z)*K;
    for (var j=0u; j<K; j++) { dst[base+j] = seeds[j]; }
}
