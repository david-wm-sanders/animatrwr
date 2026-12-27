// One workgroup per queued sample. A 2D grid keeps the full 256-tile
// batch within dispatch limits. Only the final row can contain padding.
const ROW = 1024u;
const LIMIT = 2u * LANES;
@compute @workgroup_size(1)
fn wave_arguments() {
    let attempts = atomicLoad(&deep_jobs.attempts);
    let count = min(attempts, arrayLength(&deep_jobs.jobs));
    arguments = vec4u(min(ROW, count), max(1u, (count + ROW - 1u) / ROW), 1u, attempts);
}

// Local invocation zero walks dependent links. Keep both halves in
// shared memory until they can be merged. An extra key signals overflow.
var<workgroup> staged: array<vec3u, LIMIT>;
var<workgroup> used: u32;
fn stage_list(start: Cursor) {
    var cursor = start;
    for (var i = 0u; i <= LIMIT; i++) {
        let k = next_key(&cursor);
        if k.depth < 0. { used = i; return; }
        if i < LIMIT { staged[i] = vec3u(bitcast<u32>(k.depth), k.draw, k.address); }
    }
    used = LIMIT + 1u;
}

fn decode_key(k: vec3u) -> Key {
    return Key(bitcast<f32>(k.x), k.y, k.z);
}

// All lanes exchange the same three words at each step. If the runtime
// width differs, shuffle only from self and use scalar replay below.
fn exchange(k: vec3u, lane: u32, step: u32, descending: bool, full: bool) -> vec3u {
    let peer = subgroupShuffle(k, select(lane, lane ^ step, full));
    let take_larger = ((lane & step) != 0u) != descending;
    return select(k, peer, before(decode_key(peer), decode_key(k)) != take_larger);
}

fn sort_staged(lane: u32, full: bool) {
    let empty = vec3u(bitcast<u32>(2.), 0u, 0u);
    let i = min(lane, LANES - 1u);
    var lo = select(empty, staged[i], i < used);
    var hi = select(empty, staged[i + LANES], i + LANES < used);

    // Bitonic network. The lower half ends ascending and the upper
    // half descending. The first cross-half step is local to each lane.
    for (var size = 2u; size <= LANES; size *= 2u) {
        for (var step = size / 2u; step > 0u; step /= 2u) {
            lo = exchange(lo, lane, step, (i & size) != 0u, full);
            hi = exchange(hi, lane, step, ((i + LANES) & size) != 0u, full);
        }
    }
    let swap = before(decode_key(hi), decode_key(lo));
    let first = select(lo, hi, swap);
    hi = select(hi, lo, swap);
    lo = first;
    for (var step = LANES / 2u; step > 0u; step /= 2u) {
        lo = exchange(lo, lane, step, false, full);
        hi = exchange(hi, lane, step, false, full);
    }
    if full {
        staged[i] = lo;
        staged[i + LANES] = hi;
    }
}

fn replay_wave(start: Cursor, local: u32, lane: u32, width: u32) -> vec4f {
    let active_count = subgroupAdd(1u);
    let full = width == LANES && active_count == LANES;
    if local == 0u { stage_list(start); }
    workgroupBarrier();
    sort_staged(lane, full);
    workgroupBarrier();

    // Preserve the exact far-to-near blend order. If two halves cannot
    // hold the full stack, restart from the original cursor before blending.
    var result = vec4f(0.);
    if local == 0u {
        if !full || used > LIMIT { return grouped_replay(start); }
        for (var i = 0u; i < used; i++) {
            result = over(colour(decode_key(staged[i])), result);
        }
    }
    return result;
}

var<workgroup> accepted: u32;
@compute @workgroup_size(LANES)
fn wave_consume(@builtin(workgroup_id) id: vec3u,
                @builtin(local_invocation_index) local: u32,
                @builtin(subgroup_invocation_id) lane: u32,
                @builtin(subgroup_size) width: u32) {
    let index = id.y * ROW + id.x;
    if local == 0u {
        accepted = min(atomicLoad(&deep_jobs.attempts), arrayLength(&deep_jobs.jobs));
    }
    if index >= workgroupUniformLoad(&accepted) { return; }
    let job = deep_jobs.jobs[index];
    let result = replay_wave(reopen(job), local, lane, width);
    if local == 0u { write_sample(job.x, result); }
}
