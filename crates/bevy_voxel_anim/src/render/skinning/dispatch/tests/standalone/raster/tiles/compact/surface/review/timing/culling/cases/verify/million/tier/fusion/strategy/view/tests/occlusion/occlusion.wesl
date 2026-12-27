// Stage 9.5. A workgroup handles one contiguous range of one actor.
// Check the view bit before transforming a point or reading a shared centre.
import bevy_voxel_anim::shaders::raster::footprint::{Draw, draw, square_at};
import bevy_voxel_anim::shaders::raster::candidate::{Candidate, posed, colour_square, project_candidate};

@group(0) @binding(0) var<storage,read> draws: array<Draw>;
@group(0) @binding(3) var<storage,read_write> projected: array<Candidate>;
@group(0) @binding(15) var<storage,read> selected: array<u32>;
@group(0) @binding(19) var<storage,read> jobs: array<vec2<u32>>;

@compute @workgroup_size(128)
fn project_visible(@builtin(workgroup_id) group: vec3<u32>,
                   @builtin(local_invocation_index) lane: u32) {
    let job = jobs[group.x];
    draw = draws[job.x];
    let point = job.y + lane;
    if point >= draw.count { return; }
    if (selected[draw.phase >> 5u] & (1u << (draw.phase & 31u))) == 0u { return; }
    let id = draw.rank_start + point;
    @if(FUSED) {
        // The fused comparison binds a single actor's pose page.
        let world = draw.world_from_local * posed(point);
        projected[id] = colour_square(point, 0u, square_at(world, 0u));
    }
    @if(!FUSED) projected[id] = project_candidate(point, 0u);
}

// Cameras submit in order. Remove work completed by the first camera
// from the second camera's skin row only. Its projection row is independent.
@group(0) @binding(11) var<storage,read> earlier: array<u32>;
@group(0) @binding(12) var<storage,read_write> later: array<u32>;

@compute @workgroup_size(64)
fn missing(@builtin(global_invocation_id) p: vec3<u32>) {
    if p.x < arrayLength(&later) / 2u { later[p.x] &= ~earlier[p.x]; }
}
