// Stage 6D single-character storage comparison. Both paths use baked
// candidates. Extra reserved space never changes the active pixel count.
import bevy_animated_pointclouds::shaders::raster::footprint::Candidate;
import bevy_animated_pointclouds::shaders::common::colour::linear_rgba8;

@if(NARROW)
@group(0) @binding(0) var<storage, read> owners: array<vec2<u32>>;
@if(!NARROW)
@group(0) @binding(0) var<storage, read> hits: array<vec4<u32>>;
@group(0) @binding(1) var<storage, read> records: array<Candidate>;
@group(0) @binding(2) var<storage, read_write> output: array<vec4<f32>>;

fn colour(i: u32) -> u32 {
    @if(NARROW) {
        let hit = owners[i];
        if hit.y == 0u || bitcast<f32>(hit.x) < 0.0 { return 0u; }
        let local = hit.y - 1u;
        let count = arrayLength(&records) / 2u;
        return records[(local >> 1u) + (local & 1u) * count].color;
    }
    @if(!NARROW) return hits[i].y;
}

@compute @workgroup_size(128)
fn resolve_surface(@builtin(global_invocation_id) thread: vec3<u32>) {
    if thread.x >= arrayLength(&output) { return; }
    var sum = vec4<f32>(0.0);
    for (var lane = 0u; lane < 4u; lane++) {
        let c = linear_rgba8(colour(thread.x * 4u + lane));
        sum += vec4<f32>(c.rgb * c.a, c.a);
    }
    output[thread.x] = sum * 0.25;
}
