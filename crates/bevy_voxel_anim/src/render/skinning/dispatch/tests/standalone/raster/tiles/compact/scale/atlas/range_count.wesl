// Plan 38, 4C. One workgroup per visible 128-point range. The matched
// split control reads the same ranks that the fused path projects here.
import bevy_voxel_anim::shaders::raster::footprint::draw;
import bevy_voxel_anim::shaders::raster::candidate::{Candidate, project_candidate};
import bevy_voxel_anim::shaders::raster::compact::{records, select_range};
import bevy_voxel_anim::shaders::raster::atlas::{regions, visit_actor, visit_grouped};

@compute @workgroup_size(128)
fn range_count(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
    @if(GROUPED_COUNT) @builtin(subgroup_invocation_id) lane: u32,
) {
    let point = select_range(group.x, local);
    // The packed row can move after culling. Its phase still identifies
    // the original region in this page. Only the main layer is enabled.
    let region = regions[draw.phase];
    let rank = draw.rank_start + point;
    var candidate = Candidate();
    if point < draw.count {
        @if(RELOAD) candidate = records[rank];
        @if(!RELOAD) {
            candidate = project_candidate(point, 0u);
            // Scatter and shading need the original rank even when clipped.
            records[rank] = candidate;
        }
    }
    // Empty lanes produce no writes but must join the wave collectives.
    @if(GROUPED_COUNT) visit_grouped(region, candidate, rank, lane);
    @if(!GROUPED_COUNT) visit_actor(region, candidate, rank, false);
}
