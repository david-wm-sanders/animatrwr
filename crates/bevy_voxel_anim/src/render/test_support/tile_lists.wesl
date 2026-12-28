// 9.4D.3–4. The projection path supplies one clipped tile rectangle per
// triangle, followed by the cloud reservation. Preserve the original
// triangle rank for equal-depth fragments regardless of scatter order.
import bevy_voxel_anim::shaders::raster::compact::{cursors, headers, ids, rejected, failed};

struct ViewSpans {
    columns: u32,
    slots: u32, // Only bounded append uses this word in the aligned header.
    rectangles: array<vec4<u32>>,
}
@group(0) @binding(0) var<storage, read> spans: ViewSpans;

// A pane or cloud can cover thousands of tiles. Give each span one
// workgroup and let consecutive lanes visit neighbouring tiles in a row.
fn visit_span(rank: u32, lane: u32, scatter: bool) {
    let rect = spans.rectangles[rank];
    let extent = rect.zw - rect.xy;
    // Reserve a list entry for cloud coverage even in a mesh-free tile.
    // This marker never becomes a draw or collapses the two winners.
    let id = select(rank, 0xffffffffu, rank == arrayLength(&spans.rectangles) - 1u);
    for (var i = lane; i < extent.x * extent.y; i += 128u) {
        let xy = rect.xy + vec2<u32>(i % extent.x, i / extent.x);
        let tile = xy.y * spans.columns + xy.x;
        let slot = atomicAdd(&cursors[tile], 1u);
        @if(APPEND) {
            // Count every visit but never spill into another tile. One
            // overflow invalidates this whole view before hardware capture.
            if slot < spans.slots {
                ids[tile * spans.slots + slot] = id;
            } else {
                atomicStore(&failed, 2u);
            }
        }
        @if(!APPEND) if scatter { ids[headers[tile].offset + slot] = id; }
    }
}

@if(APPEND) @compute @workgroup_size(128)
fn append_spans(@builtin(workgroup_id) group: vec3<u32>,
                @builtin(local_invocation_index) lane: u32) {
    visit_span(group.x, lane, false);
}

@if(!APPEND) @compute @workgroup_size(128)
fn count_spans(@builtin(workgroup_id) group: vec3<u32>,
               @builtin(local_invocation_index) lane: u32) {
    visit_span(group.x, lane, false);
}

@if(!APPEND) @compute @workgroup_size(128)
fn scatter_spans(@builtin(workgroup_id) group: vec3<u32>,
                 @builtin(local_invocation_index) lane: u32) {
    if rejected == 0u { visit_span(group.x, lane, true); }
}
