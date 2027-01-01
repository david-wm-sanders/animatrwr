// 3 of 3 — Predict sample ownership in compute and compare with hardware.
// Replay::capture in replay.rs dispatches these steps in order.
//   raster(0)  — Find the nearest depth at each sample.
//   raster(1)  — Break ties at that depth and check every coverage hit.
//   leftovers  — Count hardware hits that compute missed.
// Hardware IDs and coverage bits explain discrepancies. They never choose
// the compute winner. Frame::prediction in mod.rs decodes the result.
// Shared with owners.wesl and Replay::jobs/readback. Indices are u32 words.
//     0–511   coverage start per character slot
//   512–514   tile side in pixels, duplicate hardware hits, oversized footprints
//   515–516   compute-only hits, main then outline
//   517–518   hardware-only hits, main then outline
//   519       words per point per layer
//   520–521   all hardware hits, main then outline
//   522–525   optional redraw audit (occupied, ID, depth, colour differences)
//   526–527   resolved non-clear control pixels and unequal RGBA pixels
//   528 onward   coverage bits ordered by draw, point, layer, pixel and sample
@group(0) @binding(4) var<storage, read_write> ledger: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read_write> depth: array<atomic<u32>>;
@group(0) @binding(6) var<storage, read_write> ranks: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read> reference: array<u32>;

// The first three planes hold nearest depths for reliable occluders at
// margins 1, 2 and 4. Next come the original 24-setting masks, one word
// per posed point, then a word-aligned bitset per character for compact.wgsl.
// Margin zero reuses the strict depth plane above.
@group(0) @binding(8) var<storage, read_write> conservative: array<atomic<u32>>;

// One bit per allowed reverse-Z gap in representable float steps (ULPs).
// Keep exact ties regardless of draw order. The hardware redraw resolves them.
fn depth_mask(z: u32, nearest: u32) -> u32 {
    let gap = max(nearest, z) - z;
    return u32(gap == 0u)
        | (u32(gap <= 1u) << 1u)
        | (u32(gap <= 2u) << 2u)
        | (u32(gap <= 4u) << 3u)
        | (u32(gap <= 8u) << 4u)
        | (u32(gap <= 16u) << 5u);
}

@compute @workgroup_size(128)
fn raster(@builtin(global_invocation_id) id: vec3<u32>) {
    // X walks the model's points. Each pair of Y rows represents one draw,
    // main first and outline second. Shorter models skip the padded X lanes.
    let draw = id.y >> 1u;
    let job = jobs[draw];
    let point = id.x;
    let layer = id.y & 1u;
    if point >= job.count { return; }
    let ch = cloud_instances[job.slot];
    let center = centres[job.centre_start + point] * ch.world_from_local;
    let clip = project(center);
    // The reference views keep billboards clear of the near plane. This
    // centre test does not clip triangles that straddle it.
    if clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return; }

    let quad = corners(center, ch, layer);
    let tl = vec2<i32>(quad.a.xy);
    let br = vec2<i32>(quad.b.xy);
    let bl = vec2<i32>(quad.c.xy);
    let tr = vec2<i32>(quad.d.xy);
    let lo = min(min(tl, br), min(bl, tr));
    let hi = max(max(tl, br), max(bl, tr));
    // Rounded corners can disagree by a subpixel. Only the interior of
    // both edges can safely hide another point. Test potential survivors
    // against the outer rectangle instead, including the widest margin.
    let inner_lo = vec2<i32>(max(tl.x, bl.x), max(tl.y, tr.y));
    let inner_hi = vec2<i32>(min(tr.x, br.x), min(bl.y, br.y));
    let stride = cam.size.x * cam.size.y * 4u;
    var keep = 0u;
    var survives = false;
    let start = max((lo - 4) >> vec2<u32>(8u), vec2<i32>(0));
    let end = min((hi + 4 + 255) >> vec2<u32>(8u), vec2<i32>(cam.size));
    if any(end <= start) { return; }
    // A larger footprint could wrap two hits onto one bit in owners.wesl.
    // Signal an invalid measurement so the CPU rejects the frame.
    if any(hi - lo > vec2<i32>(i32(cam.tile) * 256)) {
        atomicAdd(&ledger[514], 1u);
        return;
    }
    // Hardware uses GreaterEqual, so later primitives win equal depths.
    // Sorting by draw, then layer, then point reproduces submission order.
    // The hardware ID sorts by slot, point, layer and cannot break these ties.
    let rank = 1u + ((draw << 15u) | (layer << 14u) | point);
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let pixel = vec2<i32>(x, y);
            let first = (u32(y) * cam.size.x + u32(x)) * 4u;
            for (var lane = 0u; lane < 4u; lane++) {
                let pos = pixel * 256 + samples[lane];
                if any(pos < lo - 4) || any(pos >= hi + 4) { continue; }
                let lower = edge(bl, tl, pos) && edge(tl, br, pos) && edge(br, bl, pos);
                let upper = edge(tl, tr, pos) && edge(tr, br, pos) && edge(br, tl, pos);
                let hit = all(pos >= lo) && all(pos < hi) && (lower || upper);
                // Approximate depth with one corner per triangle. The audit measures
                // the resulting error against the hardware depth attachment.
                let z = bitcast<u32>(select(quad.b.z, quad.c.z, lower));
                let i = first + lane;
                // Pass 0. Larger means nearer in reverse Z. Non-negative float
                // bits sort in the same order as unsigned integers. Finish this
                // dispatch before selecting IDs so a late depth write cannot
                // leave an earlier, farther owner attached to the sample.
                if cam.pass_id == 0u {
                    if !hit { continue; }
                    atomicMax(&depth[i], z);
                    for (var j = 0u; j < 3u; j++) {
                        let margin = i32(1u << j);
                        if all(pos >= inner_lo + margin) && all(pos < inner_hi - margin) {
                            atomicMax(&conservative[j * stride + i], z);
                        }
                    }
                    continue;
                }

                // Pass 1. Each margin gets six bits. A sample in the expanded
                // fringe can save this point, but never enters the strict audit.
                if hit {
                    keep |= depth_mask(z, atomicLoad(&depth[i]) & 0x7fffffffu);
                }
                for (var j = 0u; j < 3u; j++) {
                    let margin = i32(1u << j);
                    if all(pos >= lo - margin) && all(pos < hi + margin) {
                        let nearest = atomicLoad(&conservative[j * stride + i]);
                        keep |= depth_mask(z, nearest) << (6u * (j + 1u));
                    }
                }
                // Test the chosen setting directly, independently of the
                // 24-bit audit result. Plane zero uses a 1/256 px inset.
                // Four positive float steps tolerate near ties in reverse Z.
                if !survives && all(pos >= lo - 1) && all(pos < hi + 1) {
                    survives = z + 4u >= atomicLoad(&conservative[i]);
                }
                if !hit { continue; }

                // Pass 1 checks coverage even for points that lose on depth.
                // Set depth bit 31 if compute covered the hardware winner here.
                // Its original sign bit was zero. Mask it out for depth tests.
                let item = 1u + ((job.slot << 15u) | (point << 1u) | layer);
                if reference[i] == item { atomicOr(&depth[i], 0x80000000u); }

                // Clear the exact bit set by owners.wesl. An already clear bit
                // means only compute covered this point, layer and sample.
                let xy = vec2<u32>(pixel) & vec2<u32>(cam.tile - 1u);
                let bit = (((point * 2u + layer) * cam.tile + xy.y) * cam.tile + xy.x) * 4u + lane;
                let flag = 1u << (bit & 31u);
                let old = atomicAnd(&ledger[job.coverage_start + (bit >> 5u)], ~flag);
                if (old & flag) == 0u { atomicAdd(&ledger[515u + layer], 1u); }

                // Only nearest candidates compete. Store the compute-only flag
                // below the rank so it follows the winner without changing order.
                // If both winners covered each other's sample, an ID mismatch
                // points to depth or tie order rather than a coverage edge.
                if (atomicLoad(&depth[i]) & 0x7fffffffu) == z {
                    atomicMax(&ranks[i], (rank << 1u) | u32((old & flag) == 0u));
                }
            }
        }
    }
    // Main and outline can mark the same point. Only the compact pass
    // assigns destinations, once both layers have finished writing.
    if survives {
        atomicOr(&conservative[job.mask_start + point / 32u], 1u << (point % 32u));
    }
    if keep != 0u {
        atomicOr(&conservative[3u * stride + job.centre_start + point], keep);
    }
}

// One bit remains for every sample the hardware alone covered. Skip the
// header and stride by the total invocation count (1024 groups of 128).
// Each point has two equal-sized tiles, so even tiles are main and odd
// tiles are outline, including across character boundaries.
@compute @workgroup_size(128)
fn leftovers(@builtin(global_invocation_id) id: vec3<u32>) {
    for (var i = 528u + id.x; i < arrayLength(&ledger); i += 128u * 1024u) {
        let leftover = atomicLoad(&ledger[i]);
        if leftover != 0u {
            let layer = (i - 528u) / atomicLoad(&ledger[519]) % 2u;
            atomicAdd(&ledger[517u + layer], countOneBits(leftover));
        }
    }
}
