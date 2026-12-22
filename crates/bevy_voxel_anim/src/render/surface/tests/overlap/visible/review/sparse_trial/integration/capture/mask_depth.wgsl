// Diagnostic capture only. The reference colour words carry the four
// reconstructed depths for inspection. No colour payload is needed here.
// Lane offsets are from the pixel centre, with screen Y increasing down.
@group(0) @binding(7) var<storage, read_write> probes: array<Node>;

fn probe_depth(f: Fragment, coverage: u32, quantise: bool) {
    let gradient = vec2f(dpdx(f.depth), dpdy(f.depth));
    let g = select(gradient, unpack2x16float(pack2x16float(gradient)), quantise);
    let z = vec4f(f.depth)
          + vec4f(-0.125, 0.375, -0.375, 0.125) * g.x
          + vec4f(-0.375, -0.125, 0.125, 0.375) * g.y;
    let pixel = vec2u(f.position.xy);
    let width = textureDimensions(opaque).x;
    var mask = coverage & 15u;
    for (var lane = 0u; lane < 4u; lane++) {
        if z[lane] < textureLoad(opaque,vec2i(pixel),i32(lane)) {
            mask &= ~(1u << lane);
        }
    }
    if mask == 0u || f.colour.a <= 0. { discard; }
    let i = atomicAdd(&lists.attempted, 1u);
    if i >= arrayLength(&probes) { return; }
    let link = atomicExchange(&lists.heads[pixel.y * width + pixel.x], i + 1u);
    probes[i] = Node(z, f.depth, f.key, link, mask);
}

@fragment
fn probe_float(f: Fragment, @builtin(sample_mask) mask: u32) { probe_depth(f, mask, false); }
@fragment
fn probe_half(f: Fragment, @builtin(sample_mask) mask: u32) { probe_depth(f, mask, true); }
