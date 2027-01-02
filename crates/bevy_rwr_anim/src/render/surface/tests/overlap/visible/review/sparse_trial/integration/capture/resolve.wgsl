// Plan 37, first mixed reference. Appended to the compact cloud shader.
// Mesh draw/primitive keys follow every cloud draw at an exact depth tie.
// Neither the link order nor a sparse tile's atomic reservation is a tie key.
struct Region {
    origin: vec2u,
    size: vec2u,
    background: vec4f,
}

@group(0) @binding(10) var<storage, read> heads: array<u32>;
@group(0) @binding(12) var<uniform> region: Region;

// Specialise at pipeline creation. Defaults keep the exact selection control.
override NETWORK_KEYS: u32 = 0u;
fn blend_mixed(pick: Candidate, draws: u32, back: vec4f) -> vec4f {
    if pick.draw < draws {
        let w = shade(jobs[pick.draw], ordered_input[pick.index]);
        return compact_over(w, back);
    }
    let front = mesh_colour(pick.index);
    return front + (1. - front.a) * back;
}

// Reference selection sort uses constant private space. Search both inputs
// for the next far-to-near key, including all layers of a valid deep stack.
// Keep this slow path as a comparison for bounded tile-local sorts.
fn merge_sample(id: vec3u, head: u32, wall: f32, cloud_mask: u32) -> vec4f {
    let draws = arrayLength(&jobs);
    var result = region.background;
    var last = NONE;
    loop {
        var pick = NONE;
        for (var draw = 0u; draw < draws; draw++) {
            if (cloud_mask & (1u << draw)) == 0u { continue; }
            let c = candidate_at(id, draw, wall);
            if c.draw != END && earlier(last, c) && (pick.draw == END || earlier(c, pick)) {
                pick = c;
            }
        }
        var link = head;
        var visited = 0u;
        while link != 0u {
            if link > heads[0] || visited >= heads[0] { return vec4f(-1.); }
            let node = mesh_meta(link - 1u, id.z);
            let c = Candidate(node.depth, draws + node.key, link - 1u);
            if node.depth >= wall && earlier(last, c) && (pick.draw == END || earlier(c, pick)) {
                pick = c;
            }
            link = node.next;
            visited++;
        }
        if pick.draw == END { break; }
        result = blend_mixed(pick, draws, result);
        last = pick;
    }
    return result;
}

// Use named keys throughout. Test whether removing dynamic private-array
// indexing helps DX12 while keeping the same comparison and blend rules.
fn compare_keys(a: ptr<function, Candidate>, b: ptr<function, Candidate>) {
    if earlier(*b, *a) {
        let tmp = *a;
        *a = *b;
        *b = tmp;
    }
}

fn merge_network(id: vec3u, head: u32, wall: f32, cloud_mask: u32) -> vec4f {
    let draws = arrayLength(&jobs);
    var a = NONE;
    var b = NONE;
    var c = NONE;
    var d = NONE;
    var e = NONE;
    var f = NONE;
    var g = NONE;
    var h = NONE;
    var count = 0u;
    var draw = 0u;
    var link = head;
    var visited = 0u;
    // Read clouds, then the mesh list. Only visible contributions consume
    // keys. On overflow restart selection from both unmodified inputs.
    while draw < draws || link != 0u {
        var key = NONE;
        if draw < draws {
            if (cloud_mask & (1u << draw)) != 0u {
                key = candidate_at(id, draw, wall);
            }
            draw++;
        } else {
            if link > heads[0] || visited >= heads[0] { return vec4f(-1.); }
            let node = mesh_meta(link - 1u, id.z);
            if node.depth >= wall {
                key = Candidate(node.depth, draws + node.key, link - 1u);
            }
            link = node.next;
            visited++;
        }
        if key.draw == END { continue; }
        // Check capacity before assigning a slot. Returning from a nested
        // switch here failed to replay nine-contribution samples on DX12.
        if count >= NETWORK_KEYS { return merge_sample(id, head, wall, cloud_mask); }
        switch count {
            case 0u: { a = key; }
            case 1u: { b = key; }
            case 2u: { c = key; }
            case 3u: { d = key; }
            case 4u: { e = key; }
            case 5u: { f = key; }
            case 6u: { g = key; }
            default: { h = key; }
        }
        count++;
    }

    // Sort pairs, then minima and maxima, then the two middle keys.
    // Omit every comparator touching an absent key on shorter stacks.
    if count == 0u { return region.background; }
    if count >= 2u { compare_keys(&a, &b); }
    if count >= 4u { compare_keys(&c, &d); }
    if count >= 3u { compare_keys(&a, &c); }
    if count >= 4u { compare_keys(&b, &d); }
    if count >= 3u { compare_keys(&b, &c); }

    // Batcher odd-even merge. Sort E-H like A-D, then merge the
    // even and odd positions separately and compare adjacent pairs.
    // Unused keys are a suffix and never participate in a comparison.
    if NETWORK_KEYS == 8u && count > 4u {
        if count >= 6u { compare_keys(&e, &f); }
        if count == 8u { compare_keys(&g, &h); }
        if count >= 7u { compare_keys(&e, &g); }
        if count == 8u { compare_keys(&f, &h); }
        if count >= 7u { compare_keys(&f, &g); }

        compare_keys(&a, &e);
        if count >= 7u { compare_keys(&c, &g); }
        compare_keys(&c, &e);
        if count >= 6u { compare_keys(&b, &f); }
        if count == 8u { compare_keys(&d, &h); }
        if count >= 6u { compare_keys(&d, &f); }

        compare_keys(&b, &c);
        compare_keys(&d, &e);
        if count >= 7u { compare_keys(&f, &g); }
    }

    var result = blend_mixed(a, draws, region.background);
    if count >= 2u { result = blend_mixed(b, draws, result); }
    if count >= 3u { result = blend_mixed(c, draws, result); }
    if count >= 4u { result = blend_mixed(d, draws, result); }
    if NETWORK_KEYS == 8u {
        if count >= 5u { result = blend_mixed(e, draws, result); }
        if count >= 6u { result = blend_mixed(f, draws, result); }
        if count >= 7u { result = blend_mixed(g, draws, result); }
        if count == 8u { result = blend_mixed(h, draws, result); }
    }
    return result;
}

fn inputs_fit() -> bool {
    return heads[0] <= mesh_capacity() && slots[0] <= arrayLength(&ordered_input) / tile_samples();
}

fn write_mixed(local: vec3u, mask: u32, valid: bool) {
    let sample = (local.y * region.size.x + local.x) * 4u + local.z;
    // A negative alpha rejects the whole verification image. Never present
    // a partial frame after either producer runs out of capacity.
    var rgba = vec4f(-1.);
    if valid {
        let id = vec3u(local.xy + region.origin, local.z);
        let wall = textureLoad(scene, vec2i(id.xy), i32(id.z));
        var head = 0u;
        if (mask & 0x80000000u) != 0u { head = heads[1u + sample]; }
        if NETWORK_KEYS != 0u {
            rgba = merge_network(id, head, wall, mask);
        } else {
            rgba = merge_sample(id, head, wall, mask);
        }
    }
    packed_output[sample] = vec2u(pack2x16float(rgba.rg), pack2x16float(rgba.ba));
}

@compute @workgroup_size(8, 8)
fn resolve_mixed(@builtin(global_invocation_id) local: vec3u) {
    if any(local.xy >= region.size) { return; }
    write_mixed(local, 0xffffffffu, inputs_fit());
}
