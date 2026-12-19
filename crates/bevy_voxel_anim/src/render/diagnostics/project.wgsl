// 3 of 3 — Predict sample ownership in compute and compare with hardware.
// Replay::capture in replay.rs dispatches these steps in order.
//   raster(0)  — Find the nearest depth at each sample.
//   raster(1)  — Break ties at that depth and check every coverage hit.
//   leftovers  — Count hardware hits that compute missed.
// Hardware IDs and coverage bits explain discrepancies. They never choose
// the compute winner. Frame::prediction in mod.rs decodes the result.
struct Camera {
    clip_from_world: mat4x4<f32>,
    world_from_view: mat4x4<f32>,
    size: vec2<u32>,
    tile: u32,
    pass_id: u32,
}

// Mirror the renderer's 64-byte character row.
struct Character {
    world_from_local: mat3x4<f32>,
    color: u32,
    pose: u32,
    offset: u32,
    widths: u32,
}

@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<storage, read> characters: array<Character>;
@group(0) @binding(2) var<storage, read> centres: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> jobs: array<Job>;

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

// Standard Vulkan 4× sample locations in 1/256 pixel units.
const samples = array<vec2<i32>, 4>(
    vec2<i32>(96, 32), vec2<i32>(224, 96), vec2<i32>(32, 160), vec2<i32>(160, 224),
);

fn project(world: vec3<f32>) -> vec4<f32> {
    return cam.clip_from_world * vec4<f32>(world, 1.0);
}

// Match skinned_billboard.wesl. Return screen x/y in subpixel units and
// reverse-Z depth in [0, 1]. Only x/y are rounded to the coverage grid.
fn vertex(center: vec3<f32>, corner: vec2<f32>, width: f32, bias: f32) -> vec3<f32> {
    let world = center
        + (cam.world_from_view[0].xyz * corner.x + cam.world_from_view[1].xyz * corner.y) * width;
    let clip = project(world);
    let inv_w = 1.0 / clip.w;
    var z = clip.z;
    // Push the outline away in depth only. Projecting the shifted x/y too
    // would shrink the outline and alter which samples it reaches.
    if bias > 0.0 && clip.w > 0.0 && clip.z >= 0.0 && clip.z <= clip.w {
        let biased = project(world - cam.world_from_view[2].xyz * bias);
        if biased.w > 0.0 {
            z = clamp((biased.z / biased.w) * clip.w, 0.0, clip.z);
        }
    }
    let extent = vec2<f32>(cam.size) * 0.5;
    let screen = fma(clip.xy * inv_w, vec2<f32>(extent.x, -extent.y), extent);
    return vec3<f32>(round(screen * 256.0), z * inv_w);
}

// The cross product tests which side of a directed edge contains the sample.
// On the edge itself the top-left rule gives the shared diagonal to exactly
// one triangle. Screen y increases downwards.
fn edge(a: vec2<i32>, b: vec2<i32>, p: vec2<i32>) -> bool {
    let d = b - a;
    let v = p - a;
    let c = d.x * v.y - d.y * v.x;
    return c > 0 || (c == 0 && (d.y < 0 || (d.y == 0 && d.x > 0)));
}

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
    let ch = characters[job.slot];
    let center = centres[job.centre_start + point] * ch.world_from_local;
    let clip = project(center);
    // The reference views keep billboards clear of the near plane. This
    // centre test does not clip triangles that straddle it.
    if clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return; }

    // Both widths are half floats in tenths. The upper 15 bits of pose hold
    // a non-negative half-float bias with its zero sign bit omitted.
    let width = unpack2x16float(ch.widths)[layer] * 0.1;
    let bias = select(0.0, unpack2x16float(ch.pose >> 17u).x, layer != 0u);
    let a = vertex(center, vec2<f32>(-0.5, 0.5), width, bias);
    let b = vertex(center, vec2<f32>(0.5, -0.5), width, bias);
    let c = vertex(center, vec2<f32>(-0.5, -0.5), width, bias);
    let d = vertex(center, vec2<f32>(0.5, 0.5), width, bias);
    let tl = vec2<i32>(a.xy);
    let br = vec2<i32>(b.xy);
    let bl = vec2<i32>(c.xy);
    let tr = vec2<i32>(d.xy);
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
                let z = bitcast<u32>(select(b.z, c.z, lower));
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
