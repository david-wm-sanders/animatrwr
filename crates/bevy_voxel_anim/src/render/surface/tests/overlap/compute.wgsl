// 7C.7D.2. Compare two independent hardware winners at each sample.
// Each owner belongs to its own instance, even for a shared point page.
struct Surface {
    point_offset: u32,
    outline: u32,
    flags: u32,
    opacity: f32,
    centre_start: u32,
    edge: f32,
    width: f32,
    padding: u32,
}

// The first two fields are diagnostic. Keep ownership and depth in instance
// order so the CPU can check the inputs independently of the blend order.
struct Lane {
    owners: vec2<u32>,
    depths: vec2<f32>,
    overlay: vec4<f32>,
}

@group(0) @binding(0) var owners_a: texture_multisampled_2d<u32>;
@group(0) @binding(1) var depths_a: texture_depth_multisampled_2d;
@group(0) @binding(2) var owners_b: texture_multisampled_2d<u32>;
@group(0) @binding(3) var depths_b: texture_depth_multisampled_2d;
@group(0) @binding(4) var scene: texture_depth_multisampled_2d;
@group(0) @binding(5) var<storage, read> points_a: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read> points_b: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read> centres: array<vec4<f32>>;
@group(0) @binding(8) var<uniform> surfaces: array<Surface, 2>;
@group(0) @binding(9) var<storage, read_write> output: array<Lane>;

// Screen rectangles are half-open. A sample outside this character's
// rectangle must never read a neighbouring atlas allocation.
struct Region {
    bounds: vec4<u32>,
    origin: vec4<u32>,
}
@group(0) @binding(10) var<uniform> regions: array<Region, 2>;

struct Winner {
    owner: u32,
    depth: f32,
}

fn winner(owners: texture_multisampled_2d<u32>, depths: texture_depth_multisampled_2d,
          region: Region, pixel: vec2<u32>, lane: i32) -> Winner {
    if any(pixel < region.bounds.xy) || any(pixel >= region.bounds.zw) {
        return Winner(0u, 0.);
    }
    let p = vec2<i32>(pixel - region.bounds.xy + region.origin.xy);
    return Winner(textureLoad(owners, p, lane).x, textureLoad(depths, p, lane));
}

// A zero-alpha winner contributes nothing. Its interior stays hidden.
fn colour(instance: u32, owner: u32, depth: f32, opaque: f32) -> vec4<f32> {
    if owner == 0u || depth < opaque { return vec4<f32>(0.); }
    let surface = surfaces[instance];
    let local = (owner - 1u) >> 1u;
    let index = surface.point_offset + local;
    var packed: u32;
    if instance == 0u {
        packed = points_a[index].y;
    } else {
        packed = points_b[index].y;
    }
    let point = unpack4x8unorm(packed);
    var rgb = point.rgb;
    var alpha = point.a * surface.opacity;
    if surface.width > 0. {
        let height = centres[surface.centre_start + local].y;
        alpha *= smoothstep(0., surface.width, surface.edge - height);
    }
    if ((owner - 1u) & 1u) != 0u {
        let outline = unpack4x8unorm(surface.outline);
        rgb = outline.rgb;
        alpha *= outline.a;
    }
    return vec4<f32>(rgb * alpha, alpha);
}

@compute @workgroup_size(8, 8)
fn compose(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(scene);
    if any(id.xy >= size) { return; }
    let pixel = vec2<i32>(id.xy);
    for (var lane = 0; lane < 4; lane++) {
        let first = winner(owners_a, depths_a, regions[0], id.xy, lane);
        let second = winner(owners_b, depths_b, regions[1], id.xy, lane);
        let owners = vec2<u32>(first.owner, second.owner);
        let depths = vec2<f32>(first.depth, second.depth);
        let opaque = textureLoad(scene, pixel, lane);
        let a = colour(0u, owners.x, depths.x, opaque);
        let b = colour(1u, owners.y, depths.y, opaque);
        // Reverse Z. B is drawn last and wins ties under GreaterEqual.
        let overlay = select(b + (1. - b.a) * a, a + (1. - a.a) * b, depths.x > depths.y);
        output[(id.y * size.x + id.x) * 4u + u32(lane)] = Lane(owners, depths, overlay);
    }
}

// Separate render pass. Load the stored scene colour and blend once per
// sample before the hardware resolve, using the same mask as Medium.
// The 32-byte reference keeps a diagnostic vector before each overlay.
// The compact writer stores only the overlay. Neither path resolves early.
override VECTORS_PER_SAMPLE: u32 = 2u;
@group(0) @binding(0) var<storage, read> lanes: array<vec4<f32>>;
fn overlay_at(index: u32) -> vec4<f32> {
    return lanes[(index + 1u) * VECTORS_PER_SAMPLE - 1u];
}
struct Input {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) lane: u32,
}
@vertex
fn triangle(@builtin(vertex_index) i: u32, @builtin(instance_index) lane: u32) -> Input {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Input(vec4<f32>(p * 2. - 1., 0., 1.), lane);
}
struct Fragment {
    @builtin(sample_mask) mask: u32,
    @location(0) color: vec4<f32>,
}
@fragment
fn blend(input: Input) -> Fragment {
    let p = vec2<u32>(input.pos.xy);
    let index = (p.y * textureDimensions(scene).x + p.x) * 4u + input.lane;
    return Fragment(1u << input.lane, overlay_at(index));
}

// Only the packed trial reads binding 0 as pairs. Keep all four MSAA
// samples independent until the same hardware blend and resolve.
@group(0) @binding(0) var<storage, read> packed_lanes: array<vec2<u32>>;
fn packed_sample(input: Input) -> Fragment {
    let p = vec2<u32>(input.pos.xy);
    let index = (p.y * textureDimensions(scene).x + p.x) * 4u + input.lane;
    let words = packed_lanes[index];
    let rgba = vec4<f32>(unpack2x16float(words.x), unpack2x16float(words.y));
    return Fragment(1u << input.lane, rgba);
}

@fragment
fn blend_packed(input: Input) -> Fragment {
    return packed_sample(input);
}

// Dispatch B2 leaves empty tiles untouched. Use the same 16x16 directory
// as compose_listed. Equal offsets mean no draw could write this tile.
// Mask all lanes before looking up potentially stale packed samples.
@group(0) @binding(11) var<storage, read> candidates: array<u32>;
@fragment
fn blend_masked(input: Input) -> Fragment {
    let tile = vec2<u32>(input.pos.xy) / 16u;
    let columns = (textureDimensions(scene).x + 15u) / 16u;
    let index = tile.y * columns + tile.x;
    if candidates[index] == candidates[index + 1u] {
        return Fragment(0u, vec4<f32>(0.));
    }
    return packed_sample(input);
}
