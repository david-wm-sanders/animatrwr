// 1 of 3 — Record what the hardware rasteriser covers and what survives depth.
// Replay::reference in replay.rs draws the same billboards twice.
//   COVERAGE on  — Depth testing is off. Mark every hit, even behind a torso.
//   COVERAGE off — Reverse-Z depth testing keeps the nearest ID at each sample.
// scan.wgsl reads the second draw's ID and depth attachments. project.wgsl
// checks its own coverage against the bits left behind by the first draw.
//
// skinned_billboard.wesl reserves ID zero for background. Subtract one to get
//      bits 23..15         bits 14..1          bit 0
//   [ character slot ] [ model-local point ] [ main 0 / outline 1 ]
// The slot distinguishes two characters wearing the same model.
struct Fragment {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) @interpolate(flat) id: u32,
}

@group(2) @binding(1) var<storage, read_write> covered: array<atomic<u32>>;
@group(2) @binding(2) var<storage, read_write> ledger: array<atomic<u32>>;

@fragment
fn fragment(in: Fragment, @builtin(sample_mask) mask: u32) -> @location(0) u32 {
    @if(COVERAGE)
    if mask != 0u {
        let item = in.id - 1u;

        // Hardware-only audits use one counter per point and layer. Counting
        // lanes needs no wrapped tiles and accepts arbitrarily large squares.
        let tile = atomicLoad(&ledger[512]);
        if tile == 0u {
            let offset = atomicLoad(&ledger[item >> 15u]);
            atomicAdd(&ledger[offset + (item & 32767u)], countOneBits(mask));
            return in.id;
        }

        // Coarse question — did this point's layer touch any sample anywhere?
        // Each block of 32 points uses two words, main first and outline second.
        // Many fragments may set the same bit. OR makes repeated hits harmless.
        let word = (item >> 6u) * 2u + (item & 1u);
        atomicOr(&covered[word], 1u << ((item >> 1u) & 31u));

        // Fine question — exactly which samples did this layer cover?
        // Give each point and layer a small private tile instead of a full image.
        // At the fragment stage position.xy is in pixels. Wrapping it modulo
        // the power-of-two tile size keeps neighbouring samples distinct as
        // long as the billboard fits, even when it crosses a tile boundary.
        let xy = vec2<u32>(in.clip_position.xy) & vec2<u32>(tile - 1u);

        // Low 15 bits select the point and layer within the slot. Each pixel
        // occupies four consecutive bits, one per MSAA lane. The slot's base
        // address and the bit offset divided by 32 are both measured in words.
        let bit = (((item & 32767u) * tile + xy.y) * tile + xy.x) * 4u;
        let addr = atomicLoad(&ledger[item >> 15u]) + (bit >> 5u);
        let flag = mask << (bit & 31u);
        let old = atomicOr(&ledger[addr], flag);

        // A second claim on the same sample invalidates the comparison.
        // Count individual hardware hits per layer, including occluded ones.
        if (old & flag) != 0u { atomicAdd(&ledger[513], 1u); }
        atomicAdd(&ledger[520u + (item & 1u)], countOneBits(mask));
    }
    return in.id;
}

// Matched posed-centre draws use a separate entry point. Keep colour as
// well as the original point ID so a stale pooled-colour fetch is visible.
struct RedrawOutput {
    @location(0) id: u32,
    @location(1) color: vec4<f32>,
}

@fragment
fn redraw(in: Fragment) -> RedrawOutput {
    return RedrawOutput(in.id, in.color);
}
