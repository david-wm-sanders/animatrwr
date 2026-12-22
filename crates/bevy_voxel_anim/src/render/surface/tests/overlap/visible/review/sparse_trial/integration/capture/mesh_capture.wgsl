// Live StandardMaterial triangles. The first three corners hold clip-space
// vertices in mesh index order. The fourth carries the face culling policy.
// Clip before dividing by w. A large wall can straddle the camera plane.
struct MeshFragment {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) triangle: u32,
    @location(1) @interpolate(perspective, sample) zw: vec2f,
}

@vertex
fn mesh_vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) t: u32) -> MeshFragment {
    let clip = panes[t].corners[v];
    return MeshFragment(clip, t, clip.zw);
}

@fragment
fn capture_mesh(input: MeshFragment, @builtin(front_facing) front: bool,
                @builtin(sample_index) lane: u32) {
    let tri = panes[input.triangle];
    let cull = tri.corners[3].x;
    if (front && cull > 0.) || (!front && cull < 0.) { discard; }
    let c = tri.colour;
    let f = Fragment(input.position, input.triangle + 1u, vec4f(c.rgb * c.a, c.a),
                     input.zw.x / input.zw.y);
    if !visible(f, lane) { discard; }
    append_batch(f, pixel_in_tile(f) * 4u + lane, 1u << lane);
}
