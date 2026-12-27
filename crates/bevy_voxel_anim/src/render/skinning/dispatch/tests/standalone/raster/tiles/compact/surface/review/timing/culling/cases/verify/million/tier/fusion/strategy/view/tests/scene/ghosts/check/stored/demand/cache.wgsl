// @prepare_workgroup
// 9.4F.3A. One 8 x 8 child, one MSAA sample, one cloud. Keep only
// reverse-Z in the 4 px border. Each invocation owns its full centre hit.
var<workgroup> depths: array<u32, 256>;
var<private> centre: Hit;
var<private> cached_records: u32;

fn prepare_workgroup(id: vec3u) {
    let child = id.xy / 8u;
    let row = select_cloud(id);
    if row.records != 0u {
        // Frozen record offsets start after the header, so zero means no slot.
        cached_records = row.records;
        let local = id.xy % 8u + 4u;
        for (var q = 0u; q < 4u; q++) {
            // Toggle bit 3 independently in each axis. The first write is
            // our centre. Its three partners cover the border exactly once.
            let pos = local ^ vec2u((q & 1u) * 8u, (q >> 1u) * 8u);
            let xy = child * 8u + pos - 4u;
            var hit = Hit();
            // Unsigned underflow at the top and left also fails this test.
            if all(xy < view_size()) {
                hit = body(row, vec3u(xy, id.z));
            }
            if q == 0u { centre = hit; }
            depths[pos.y * 16u + pos.x] = hit.z;
        }
        if TRACE_WORK {
            cache_work.z = 4u;
            cache_work.w = work.x;
        }
    }
    // Even empty groups and padded pixels reach the same barrier. The slot
    // stays read-only while pixels diverge during sorting and deep replay.
    workgroupBarrier();
}

fn centre_hit(row: Cloud, id: vec3u) -> Hit {
    if row.records == cached_records {
        if TRACE_WORK { cache_work.x++; }
        return centre;
    }
    return body(row, id);
}

fn neighbour_depth(row: Cloud, id: vec3u, xy: vec2u) -> u32 {
    if row.records != cached_records { return body(row, vec3u(xy, id.z)).z; }
    let pos = xy + 4u - (id.xy / 8u) * 8u;
    let i = pos.y * 16u + pos.x;
    if TRACE_WORK {
        let bit = 1u << (i % 32u);
        if i < 128u { used_low[i / 32u] |= bit; }
        else { used_high[i / 32u - 4u] |= bit; }
        cache_work.y++;
    }
    return depths[i];
}
