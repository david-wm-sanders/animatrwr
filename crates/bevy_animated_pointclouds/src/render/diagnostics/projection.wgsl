// Project each billboard exactly the same way for the full coverage audit
// and the benchmark's single visibility setting. Both dispatches use the
// same camera, posed centres and ordered jobs.
struct Camera {
    clip_from_world: mat4x4<f32>,
    world_from_view: mat4x4<f32>,
    size: vec2<u32>,
    tile: u32,
    pass_id: u32,
}

// Mirror the renderer's 64-byte character row.
struct GpuCloudInstance {
    world_from_local: mat3x4<f32>,
    color: u32,
    pose: u32,
    offset: u32,
    widths: u32,
}

@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<storage, read> cloud_instances: array<GpuCloudInstance>;
@group(0) @binding(2) var<storage, read> centres: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> jobs: array<Job>;

// Standard Vulkan and DX12 4× sample locations in 1/256 pixel units.
const samples = array<vec2<i32>, 4>(
    vec2<i32>(96, 32), vec2<i32>(224, 96), vec2<i32>(32, 160), vec2<i32>(160, 224),
);

fn project(world: vec3<f32>) -> vec4<f32> {
    return cam.clip_from_world * vec4<f32>(world, 1.0);
}

// Match skinned_billboard.wesl. Return screen x/y in subpixel units and
// reverse-Z depth in [0, 1]. Only x/y are rounded to the coverage grid.
fn vertex(center: vec3<f32>, corner: vec2<f32>, width: f32, bias: f32) -> vec3<f32> {
    let world = center
        + (cam.world_from_view[0].xyz * corner.x + cam.world_from_view[1].xyz * corner.y) * width;
    let clip = project(world);
    let inv_w = 1.0 / clip.w;
    var z = clip.z;
    // Push the outline away in depth only. Projecting the shifted x/y too
    // would shrink the outline and alter which samples it reaches.
    if bias > 0.0 && clip.w > 0.0 && clip.z >= 0.0 && clip.z <= clip.w {
        let biased = project(world - cam.world_from_view[2].xyz * bias);
        if biased.w > 0.0 {
            z = clamp((biased.z / biased.w) * clip.w, 0.0, clip.z);
        }
    }
    let extent = vec2<f32>(cam.size) * 0.5;
    let screen = fma(clip.xy * inv_w, vec2<f32>(extent.x, -extent.y), extent);
    return vec3<f32>(round(screen * 256.0), z * inv_w);
}

// The cross product tests which side of a directed edge contains the sample.
// On the edge itself the top-left rule gives the shared diagonal to exactly
// one triangle. Screen y increases downwards.
fn edge(a: vec2<i32>, b: vec2<i32>, p: vec2<i32>) -> bool {
    let d = b - a;
    let v = p - a;
    let c = d.x * v.y - d.y * v.x;
    return c > 0 || (c == 0 && (d.y < 0 || (d.y == 0 && d.x > 0)));
}

struct Corners {
    a: vec3<f32>,
    b: vec3<f32>,
    c: vec3<f32>,
    d: vec3<f32>,
}

fn corners(center: vec3<f32>, ch: GpuCloudInstance, layer: u32) -> Corners {
    // Both widths are half floats in tenths. The upper 15 bits of pose hold
    // a non-negative half-float bias with its zero sign bit omitted.
    let width = unpack2x16float(ch.widths)[layer] * 0.1;
    let bias = select(0.0, unpack2x16float(ch.pose >> 17u).x, layer != 0u);
    let a = vertex(center, vec2<f32>(-0.5, 0.5), width, bias);
    let b = vertex(center, vec2<f32>(0.5, -0.5), width, bias);
    let c = vertex(center, vec2<f32>(-0.5, -0.5), width, bias);
    let d = vertex(center, vec2<f32>(0.5, 0.5), width, bias);
    return Corners(a, b, c, d);
}
