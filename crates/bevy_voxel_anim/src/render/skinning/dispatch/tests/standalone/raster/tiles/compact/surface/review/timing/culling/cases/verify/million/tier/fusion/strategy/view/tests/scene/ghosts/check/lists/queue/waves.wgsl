// Both probes consume the same interleaved mesh data and emit two
// ranks per lane. These isolated costs cannot be added to predict a frame.
struct Cursor { link: u32 }
fn begin_sample(id: vec3u, head: u32) -> Cursor { return Cursor(head); }
fn next_key(cursor: ptr<function, Cursor>) -> Key {
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link - 1u].next;
    return mesh_key(link, 0u);
}
fn colour(k: Key) -> vec4f { return pool[k.address].rgba; }

fn emit(job: u32, i: u32) {
    output[job * LANES + i] = vec2u(staged[i].y, staged[i + LANES].y);
}

@compute @workgroup_size(LANES)
fn gather_probe(@builtin(workgroup_id) id: vec3u,
                @builtin(local_invocation_index) local: u32) {
    if local == 0u { stage_list(Cursor(id.x + 1u)); }
    workgroupBarrier();
    emit(id.x, local);
}

@compute @workgroup_size(LANES)
fn sort_probe(@builtin(workgroup_id) id: vec3u,
              @builtin(local_invocation_index) local: u32,
              @builtin(subgroup_invocation_id) lane: u32,
              @builtin(subgroup_size) width: u32) {
    // Load independently by layer to remove the linked traversal.
    let n = pool[0].pad;
    if local == 0u { used = n; }
    for (var i = local; i < n; i += LANES) {
        let k = mesh_key(i * 4096u + id.x + 1u, 0u);
        staged[i] = vec3u(bitcast<u32>(k.depth), k.draw, k.address);
    }
    workgroupBarrier();
    let active_count = subgroupAdd(1u);
    sort_staged(lane, width == LANES && active_count == LANES);
    workgroupBarrier();
    emit(id.x, local);
}
