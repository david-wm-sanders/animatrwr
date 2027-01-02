// One screen tile has a linked list of actor tiles. The link index is
// the actor tile index plus one, with zero denoting an empty list.
// Each node keeps the original actor slot, even for shared point data.
import bevy_animated_pointclouds::shaders::raster::compact::TILE;
import bevy_animated_pointclouds::shaders::raster::candidate::points;
import bevy_animated_pointclouds::shaders::common::colour::linear_rgba8;

struct View { size: vec2<u32>, opacity: vec2<f32>, }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> jobs: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read> heads: array<u32>;
@group(0) @binding(4) var<storage, read> links: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read> winners: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read_write> output: array<vec4<f32>>;

fn nearer(a: vec2<u32>, b: vec2<u32>) -> bool {
    return a.x > b.x || (a.x == b.x && a.y > b.y);
}

// Select one independent surface per actor, front to back in reverse Z.
// Equal-depth ties favour later actors. A lone tile needs just one visit.
// Revisit the list only if another non-empty surface is still behind it.
fn compose(head: u32, sample_index: u32) -> vec4<f32> {
    var limit = vec2<u32>(0xffffffffu);
    var result = vec4<f32>(0.0);
    loop {
        var next = head;
        var best = vec2<u32>(0u);
        var owner = 0u;
        var found = 0u;
        while next != 0u {
            let tile = next - 1u;
            let link = links[tile];
            next = link.y;
            let key = winners[tile * TILE * TILE * 4u + sample_index];
            let order = vec2<u32>(key.x, link.x);
            if key.y == 0u || !nearer(limit, order) { continue; }
            found++;
            if owner == 0u || nearer(order, best) {
                best = order;
                owner = key.y;
            }
        }
        if owner == 0u { break; }
        // The filter writes straight RGBA8 directly into the saved tile.
        // Classic and the bare main control retain owner IDs until here.
        @if(FILTERED) let rgba = linear_rgba8(owner);
        @if(!FILTERED) let local = owner - 1u;
        @if(!FILTERED) let colour = points[jobs[best.y].x + (local >> 1u)].packed_color;
        @if(!FILTERED) let rgba = linear_rgba8(select(colour, 0xff000000u, (local & 1u) != 0u));
        let opacity = view.opacity[best.y & 1u];
        result += vec4<f32>(rgba.rgb, 1.0) * ((1.0 - result.a) * rgba.a * opacity);
        if found == 1u { break; }
        limit = best;
    }
    return result;
}

@compute @workgroup_size(8, 8)
fn resolve_screen(@builtin(global_invocation_id) thread: vec3<u32>) {
    let size = view.size;
    if any(thread.xy >= size) { return; }
    let cell = thread.xy / TILE;
    let head = heads[cell.y * ((size.x + TILE - 1u) / TILE) + cell.x];
    let offset = thread.xy % TILE;
    var sum = vec4<f32>(0.0);
    if head != 0u {
        for (var lane = 0u; lane < 4u; lane++) {
            sum += compose(head, (offset.y * TILE + offset.x) * 4u + lane);
        }
    }
    output[thread.y * size.x + thread.x] = sum * 0.25;
}
