// One ID for each character, model-local point and layer.
// Each collision-free tile holds four sample bits per pixel.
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
        let word = (item >> 6u) * 2u + (item & 1u);
        atomicOr(&covered[word], 1u << ((item >> 1u) & 31u));
        let tile = atomicLoad(&ledger[512]);
        let xy = vec2<u32>(in.clip_position.xy) & vec2<u32>(tile - 1u);
        let bit = (((item & 32767u) * tile + xy.y) * tile + xy.x) * 4u;
        let addr = atomicLoad(&ledger[item >> 15u]) + (bit >> 5u);
        let flag = mask << (bit & 31u);
        let old = atomicOr(&ledger[addr], flag);
        if (old & flag) != 0u { atomicAdd(&ledger[513], 1u); }
        atomicAdd(&ledger[520u + (item & 1u)], countOneBits(mask));
    }
    return in.id;
}
