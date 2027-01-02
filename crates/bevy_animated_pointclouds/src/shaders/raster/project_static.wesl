// Ultra static input. One workgroup per range, no pose or skinned centres.
// Use the same rank space and owner records as compact::project.
import bevy_animated_pointclouds::shaders::formats::position_colour::{PositionColour, local_position};
import bevy_animated_pointclouds::shaders::raster::footprint::{Draw, draw, Candidate, square_at, point_appearance};

@group(0) @binding(0) var<storage, read> draws: array<Draw>;
@group(0) @binding(2) var<storage, read> points: array<PositionColour>;
@group(0) @binding(3) var<storage, read_write> records: array<Candidate>;
@group(0) @binding(19) var<storage, read> ranges: array<vec2<u32>>;
@group(0) @binding(20) var<storage, read_write> sources: array<vec2<u32>>;

@compute @workgroup_size(128)
fn project(@builtin(workgroup_id) group: vec3<u32>,
           @builtin(num_workgroups) grid: vec3<u32>,
           @builtin(local_invocation_index) lane: u32) {
    let index = group.y * grid.x + group.x;
    if index >= arrayLength(&ranges) { return; }
    let job = ranges[index];
    draw = draws[job.x];
    let i = job.y + lane;
    if i >= draw.count { return; }
    let p = points[draw.point_start + i];
    let b = square_at(draw.world_from_local * local_position(p), 0u);
    let rank = draw.rank_start + i;
    var colour = p.colour;
    @if(POINT_EFFECTS) colour = point_appearance(colour, p.position.y);
    records[rank] = Candidate(b.lo, b.hi, b.depth, colour);
    sources[rank] = vec2<u32>(job.x, colour);
}
