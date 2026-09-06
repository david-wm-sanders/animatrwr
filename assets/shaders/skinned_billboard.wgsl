#import bevy_pbr::mesh_functions::{mesh_position_local_to_world, mesh_position_world_to_clip, mesh_normal_local_to_world}
#import bevy_pbr::view_bindings::view
#import bevy_pbr::mesh_bindings::mesh

struct SkinnedUniforms {
    bones: array<mat4x4<f32>, 17>,
    point_size: f32,
    outline_color: vec4<f32>,
    outline_offset: f32,
    outline_mode: u32,
    _pad: vec3<f32>,
}

@group(2) @binding(100) var<uniform> skinned: SkinnedUniforms;

struct PointVertex {
    position: @align(4) vec4<f32>,
    normal: @align(4) vec4<f32>,
    color: @align(4) vec4<f32>,
    bone_index: @align(4) u32,
}

@group(2) @binding(101) var<storage, read> point_cloud: array<PointVertex>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) uv: vec2<f32>,
}

@vertex
fn vertex(
    @builtin(vertex_index) vertex_index: u32,
    @location(4) point_index: u32,
) -> VertexOutput {
    var out: VertexOutput;

    // Fetch the point data
    let point = point_cloud[point_index];

    // Simple skinning: translate by bone matrix (no rotation for now)
    let bone_matrix = skinned.bones[point.bone_index];
    let skinned_pos = (bone_matrix * vec4<f32>(point.position.xyz, 1.0)).xyz;
    let skinned_normal = (bone_matrix * vec4<f32>(point.normal.xyz, 0.0)).xyz;

    // Apply entity transform (mesh.transform)
    let world_from_local = mesh.transform;
    let world_position = mesh_position_local_to_world(world_from_local, vec4<f32>(skinned_pos, 1.0)).xyz;
    let world_normal = mesh_normal_local_to_world(world_from_local, skinned_normal);

    // Quad expansion
    let corners = array<vec2<f32>, 4>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5, -0.5),
        vec2<f32>(-0.5,  0.5),
        vec2<f32>( 0.5,  0.5),
    );
    let uvs = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
    );
    let idx = select(select(select(select(select(0u, 1u, vertex_index == 1u), 2u, vertex_index == 2u), 2u, vertex_index == 3u), 1u, vertex_index == 4u), 3u, vertex_index == 5u);
    let offset = corners[idx] * skinned.point_size;
    let uv = uvs[idx];

    // Billboard facing camera
    let camera_right = normalize(view.world_from_view[0].xyz);
    let camera_up = normalize(view.world_from_view[1].xyz);
    var billboard_world = world_position + camera_right * offset.x + camera_up * offset.y;

    // Outline offset
    let offset_vec = -view.forward * skinned.outline_offset;
    billboard_world = billboard_world + offset_vec * f32(skinned.outline_mode);

    out.clip_position = mesh_position_world_to_clip(vec4<f32>(billboard_world, 1.0));
    out.world_position = billboard_world;
    out.normal = world_normal;
    out.color = point.color;
    out.uv = uv;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    //let d = length(in.uv - vec2<f32>(0.5));
    //if (d > 0.5) { discard; }
    //let alpha = 1.0 - smoothstep(0.4, 0.5, d);

    //var color = in.color;
    //if (skinned.outline_mode == 1u) {
    //    color = skinned.outline_color;
    //    return vec4<f32>(color.rgb, color.a * alpha);
    //}

    //let n = normalize(in.normal);
    //let lit = color.rgb * (max(dot(n, normalize(vec3<f32>(1.0, 1.0, 0.5))), 0.0) + 0.25);
    //return vec4<f32>(lit, color.a * alpha);
    return in.color;
}