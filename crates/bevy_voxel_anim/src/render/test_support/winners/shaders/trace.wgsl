// Untimed only. Keep the original centre trace in the first 64 words of
// vec4u, followed by one record for each invocation in four 8 x 8 groups.
// No two invocations write the same record. See groups.rs for the layout.
const TRACE_WORK = true;
@group(1) @binding(3) var<storage,read_write> trace: array<vec4u>;
var<private> base: u32;
var<private> shaded: u32;
var<private> visited: u32;
var<private> scans: u32;

fn next_key(c: ptr<function, Cursor>) -> Key {
    let id = (*c).sample;
    var k = next_cloud(c);
    if k.depth < 0. && (*c).link != 0u {
        let link = (*c).link;
        (*c).link = pool[link-1u].next;
        work.w++;
        k = mesh_key(link, directory[0]);
    }
    if all(id.xy / 8u == vec2u(16u)) {
        let slot = id.z * 64u + (id.y % 8u) * 8u + id.x % 8u;
        base = 64u + 40u * slot;
        if k.depth >= 0. {
            visited++;
        } else {
            // A short traversal terminates once. The nine-key prefix
            // stops early, so only full replay scans reach this branch.
            if visited >= 9u { scans++; }
            trace[base] = work;
            trace[base+1u] = cache_work;
            trace[base+2u] = used_low;
            trace[base+3u] = used_high;
            trace[base+4u] = vec4u(visited, scans, 0u, 1u);
            if slot == 0u { trace[0] = work; }
        }
    }
    return k;
}

fn colour(k: Key) -> vec4f {
    var rgba: vec4f;
    if k.draw < directory[0] { rgba = faded(k); }
    else { rgba = pool[k.address].rgba; }
    if base != 0u {
        let key = vec4u(bitcast<u32>(k.depth),k.draw,
                        pack2x16float(rgba.rg),pack2x16float(rgba.ba));
        // The deepest fixture has 35 keys. Record the actual count even
        // on overflow so the host rejects it without corrupting a neighbour.
        if shaded < 35u { trace[base+5u+shaded] = key; }
        shaded++;
        trace[base+4u].z = shaded;
        if base == 64u && shaded < 64u { trace[shaded] = key; }
    }
    return rgba;
}
