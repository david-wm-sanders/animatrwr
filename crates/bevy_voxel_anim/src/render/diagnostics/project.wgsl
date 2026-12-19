// Diagnostic rasteriser for the two reference viewports, 4× MSAA, reverse Z.
// Two ordered dispatches let ordinary 32-bit atomics resolve depth, then ties.
struct Camera {
    clip_from_world: mat4x4<f32>,
    world_from_view: mat4x4<f32>,
    size: vec2<u32>,
    tile: u32,
    pass_id: u32,
}

// Mirror the renderer's 64-byte character row.
struct Character {
    world_from_local: mat3x4<f32>,
    color: u32,
    pose: u32,
    offset: u32,
    widths: u32,
}

struct Job {
    slot: u32,
    count: u32,
    centre_start: u32,
    coverage_start: u32,
}

@group(0) @binding(0) var<uniform> cam: Camera;
@group(0) @binding(1) var<storage, read> characters: array<Character>;
@group(0) @binding(2) var<storage, read> centres: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> jobs: array<Job>;
@group(0) @binding(4) var<storage, read_write> ledger: array<atomic<u32>>;
@group(0) @binding(5) var<storage, read_write> depth: array<atomic<u32>>;
@group(0) @binding(6) var<storage, read_write> ranks: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read> reference: array<u32>;

// Standard Vulkan 4× sample locations in 1/256 pixel units.
const samples = array<vec2<i32>, 4>(
    vec2<i32>(96, 32), vec2<i32>(224, 96), vec2<i32>(32, 160), vec2<i32>(160, 224),
);

fn project(world: vec3<f32>) -> vec4<f32> {
    return cam.clip_from_world * vec4<f32>(world, 1.0);
}

fn vertex(center: vec3<f32>, corner: vec2<f32>, width: f32, bias: f32) -> vec3<f32> {
    let world = center
        + (cam.world_from_view[0].xyz * corner.x + cam.world_from_view[1].xyz * corner.y) * width;
    let clip = project(world);
    let inv_w = 1.0 / clip.w;
    var z = clip.z;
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

// Positive winding in screen coordinates. Include only top and left edges.
fn edge(a: vec2<i32>, b: vec2<i32>, p: vec2<i32>) -> bool {
    let d = b - a;
    let v = p - a;
    let c = d.x * v.y - d.y * v.x;
    return c > 0 || (c == 0 && (d.y < 0 || (d.y == 0 && d.x > 0)));
}

@compute @workgroup_size(128)
fn raster(@builtin(global_invocation_id) id: vec3<u32>) {
    let draw = id.y >> 1u;
    let job = jobs[draw];
    let point = id.x;
    let layer = id.y & 1u;
    if point >= job.count { return; }
    let ch = characters[job.slot];
    let center = centres[job.centre_start + point] * ch.world_from_local;
    let clip = project(center);
    if clip.w <= 0.0 || clip.z < 0.0 || clip.z > clip.w { return; }
    let width = unpack2x16float(ch.widths)[layer] * 0.1;
    let bias = select(0.0, unpack2x16float(ch.pose >> 17u).x, layer != 0u);
    let a = vertex(center, vec2<f32>(-0.5, 0.5), width, bias);
    let b = vertex(center, vec2<f32>(0.5, -0.5), width, bias);
    let c = vertex(center, vec2<f32>(-0.5, -0.5), width, bias);
    let d = vertex(center, vec2<f32>(0.5, 0.5), width, bias);
    let tl = vec2<i32>(a.xy);
    let br = vec2<i32>(b.xy);
    let bl = vec2<i32>(c.xy);
    let tr = vec2<i32>(d.xy);
    let lo = min(min(tl, br), min(bl, tr));
    let hi = max(max(tl, br), max(bl, tr));
    let start = max(lo >> vec2<u32>(8u), vec2<i32>(0));
    let end = min((hi + 255) >> vec2<u32>(8u), vec2<i32>(cam.size));
    if any(end <= start) { return; }
    if any(hi - lo > vec2<i32>(i32(cam.tile) * 256)) {
        atomicAdd(&ledger[514], 1u);
        return;
    }
    let rank = 1u + ((draw << 15u) | (layer << 14u) | point);
    for (var y = start.y; y < end.y; y++) {
        for (var x = start.x; x < end.x; x++) {
            let pixel = vec2<i32>(x, y);
            let first = (u32(y) * cam.size.x + u32(x)) * 4u;
            for (var lane = 0u; lane < 4u; lane++) {
                let pos = pixel * 256 + samples[lane];
                if any(pos < lo) || any(pos >= hi) { continue; }
                let lower = edge(bl, tl, pos) && edge(tl, br, pos) && edge(br, bl, pos);
                let upper = edge(tl, tr, pos) && edge(tr, br, pos) && edge(br, tl, pos);
                if !lower && !upper { continue; }
                // Approximate depth with one corner per triangle. The audit measures
                // the resulting error against the hardware depth attachment.
                let z = bitcast<u32>(select(b.z, c.z, lower));
                let i = first + lane;
                if cam.pass_id == 0u {
                    atomicMax(&depth[i], z);
                    continue;
                }
                // The high depth bit and low rank bit carry coverage evidence only.
                // Neither can change which primitive wins.
                let item = 1u + ((job.slot << 15u) | (point << 1u) | layer);
                if reference[i] == item { atomicOr(&depth[i], 0x80000000u); }
                let xy = vec2<u32>(pixel) & vec2<u32>(cam.tile - 1u);
                let bit = (((point * 2u + layer) * cam.tile + xy.y) * cam.tile + xy.x) * 4u + lane;
                let flag = 1u << (bit & 31u);
                let old = atomicAnd(&ledger[job.coverage_start + (bit >> 5u)], ~flag);
                if (old & flag) == 0u { atomicAdd(&ledger[515u + layer], 1u); }
                if (atomicLoad(&depth[i]) & 0x7fffffffu) == z {
                    atomicMax(&ranks[i], (rank << 1u) | u32((old & flag) == 0u));
                }
            }
        }
    }
}

// One bit remains for every sample the hardware alone covered.
@compute @workgroup_size(128)
fn leftovers(@builtin(global_invocation_id) id: vec3<u32>) {
    for (var i = 528u + id.x; i < arrayLength(&ledger); i += 128u * 1024u) {
        let leftover = atomicLoad(&ledger[i]);
        if leftover != 0u {
            let layer = (i - 528u) / atomicLoad(&ledger[519]) % 2u;
            atomicAdd(&ledger[517u + layer], countOneBits(leftover));
        }
    }
}
