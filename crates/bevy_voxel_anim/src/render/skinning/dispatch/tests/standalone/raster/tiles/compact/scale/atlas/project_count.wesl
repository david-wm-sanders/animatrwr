// Projection and counting share a dispatch, but scatter still needs the
// checked offsets from the scan. Keep every original rank, even if clipped.
import bevy_voxel_anim::shaders::raster::footprint::draw;
import bevy_voxel_anim::shaders::raster::candidate::project_candidate;
import bevy_voxel_anim::shaders::raster::compact::{records, draws};
import bevy_voxel_anim::shaders::raster::atlas::{regions, visit_actor};

@compute @workgroup_size(128)
fn project_count(@builtin(global_invocation_id) thread: vec3<u32>) {
    // The batched table starts at zero. A packed row can differ from the
    // actor's directory index, so both input paths carry that index in phase.
    @if(DRAW_TABLE) draw = draws[thread.z];
    if thread.x >= draw.count { return; }
    let rank = draw.rank_start + thread.y * draw.count + thread.x;
    let candidate = project_candidate(thread.x, thread.y);
    records[rank] = candidate;
    visit_actor(regions[draw.phase], candidate, rank, false);
}
