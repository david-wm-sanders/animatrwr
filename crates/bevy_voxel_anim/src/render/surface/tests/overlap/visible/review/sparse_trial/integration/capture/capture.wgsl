// Test-only unlit panes. Four clip-space corners in TL, TR, BL, BR order.
// Stable draw and triangle numbers survive reversed draw submission.
struct Pane {
    corners: array<vec4f, 4>,
    colour: vec4f,
}
struct Fragment {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) key: u32,
    @location(1) @interpolate(flat) colour: vec4f,
    @location(2) @interpolate(linear, sample) depth: f32,
}
@group(0) @binding(0) var<storage, read> panes: array<Pane>;
@group(0) @binding(1) var opaque: texture_depth_multisampled_2d;
@group(0) @binding(2) var previous: texture_depth_multisampled_2d;

@vertex
fn vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) draw: u32) -> Fragment {
    let corner = array(0u, 2u, 1u, 1u, 2u, 3u)[v];
    let clip = panes[draw].corners[corner];
    let c = panes[draw].colour;
    return Fragment(clip, 1u + draw * 2u + v / 3u, vec4f(c.rgb * c.a, c.a), clip.z / clip.w);
}

// The comparison region is a scissor inside the original 256 x 256 view.
// Keep the readback small while retaining the exact projection.
fn address(pixel: vec2u, lane: u32) -> u32 {
    let local = pixel - vec2u(96, 124);
    return (local.y * 64u + local.x) * 4u + lane;
}

fn visible(f: Fragment, lane: u32) -> bool {
    return f.colour.a > 0. && f.depth >= textureLoad(opaque, vec2i(f.position.xy), i32(lane));
}

struct Layer {
    @location(0) rgba: vec4f,
    @location(1) key: u32,
    @builtin(frag_depth) depth: f32,
}

// D writes private colour, identity and reverse-Z depth. The opaque
// attachment is read-only. A cleared previous layer ends that sample.
@fragment
fn first(f: Fragment, @builtin(sample_index) lane: u32) -> Layer {
    if !visible(f, lane) { discard; }
    return Layer(f.colour, f.key, f.depth);
}

@fragment
fn peel(f: Fragment, @builtin(sample_index) lane: u32) -> Layer {
    let z = textureLoad(previous, vec2i(f.position.xy), i32(lane));
    if !visible(f, lane) || f.depth >= z { discard; }
    return Layer(f.colour, f.key, f.depth);
}

// A stores one entry per covered sample, with 1-based links. Never
// publish a link when allocation fails. The host rejects the whole case.
struct Node {
    rgba: vec4f,
    depth: f32,
    key: u32,
    next: u32,
    pad: u32,
}
struct Lists {
    attempted: atomic<u32>,
    heads: array<atomic<u32>>,
}
@group(0) @binding(3) var<storage, read_write> lists: Lists;
@group(0) @binding(4) var<storage, read_write> nodes: array<Node>;

fn append_node(f: Fragment, sample: u32) {
    let index = atomicAdd(&lists.attempted, 1u);
    if index >= arrayLength(&nodes) { return; }
    let link = atomicExchange(&lists.heads[sample], index + 1u);
    nodes[index] = Node(f.colour, f.depth, f.key, link, 0u);
}

@fragment
fn collect(f: Fragment, @builtin(sample_index) lane: u32) {
    if !visible(f, lane) { discard; }
    append_node(f, address(vec2u(f.position.xy), lane));
}

// Matched full-screen baseline. Same list address without the tile atomic.
@fragment
fn collect_dense(f: Fragment, @builtin(sample_index) lane: u32) {
    if !visible(f, lane) { discard; }
    let pixel = vec2u(f.position.xy);
    append_node(f, (pixel.y * textureDimensions(opaque).x + pixel.x) * 4u + lane);
}

// The full-view trial has no cloud scissor. Each accepted mesh sample
// marks its tile, even where there is no projected character rectangle.
@fragment
fn collect_view(f: Fragment, @builtin(sample_index) lane: u32) {
    if !visible(f, lane) { discard; }
    let pixel = vec2u(f.position.xy);
    let size = textureDimensions(opaque);
    let tile = (pixel.y / 8u) * ((size.x + 7u) / 8u) + pixel.x / 8u;
    atomicStore(&lists.heads[size.x * size.y * 4u + tile], 0x80000000u);
    append_node(f, (pixel.y * size.x + pixel.x) * 4u + lane);
}

// The scatter trial reuses the head words, laid out tile first. A complete
// 8x8 tile owns 64 pixels x 4 consecutive sample counters.
fn tile_sample(pixel: vec2u, lane: u32) -> u32 {
    let tile = (pixel.y / 8u) * (textureDimensions(opaque).x / 8u) + pixel.x / 8u;
    return (tile * 64u + (pixel.y % 8u) * 8u + pixel.x % 8u) * 4u + lane;
}

@fragment
fn count_samples(f: Fragment, @builtin(sample_index) lane: u32) {
    if !visible(f, lane) { discard; }
    atomicAdd(&lists.heads[tile_sample(vec2u(f.position.xy), lane)], 1u);
}

// Replay exactly the same coverage, depth and alpha test. The scan left
// exclusive ends in the counters. Counting backwards leaves starts for
// the resolver, even if the pool overflowed and the frame must be rejected.
@fragment
fn scatter_samples(f: Fragment, @builtin(sample_index) lane: u32) {
    if !visible(f, lane) { discard; }
    let cursor = tile_sample(vec2u(f.position.xy), lane);
    let index = atomicSub(&lists.heads[cursor], 1u) - 1u;
    if index >= arrayLength(&nodes) { return; }
    nodes[index] = Node(f.colour, f.depth, f.key, 0u, 0u);
}

// Read D before reusing its targets. Store the same fields as A so the
// CPU verifier can check raw coverage and depth before any composition.
@group(0) @binding(5) var colours: texture_multisampled_2d<f32>;
@group(0) @binding(6) var keys: texture_multisampled_2d<u32>;

@compute @workgroup_size(8,8)
fn inspect(@builtin(global_invocation_id) id: vec3u) {
    let xy = id.xy + vec2u(96,124);
    let pixel = vec2i(xy);
    let lane = i32(id.z);
    nodes[address(xy,id.z)] = Node(textureLoad(colours,pixel,lane),
        textureLoad(previous,pixel,lane), textureLoad(keys,pixel,lane).x, 0u, 0u);
}
