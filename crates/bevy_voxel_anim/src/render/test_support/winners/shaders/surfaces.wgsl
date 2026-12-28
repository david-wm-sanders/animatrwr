// The first words hold the mesh rank base and composition grid width.
// Tile offsets then address the overlapping instance records. The last
// offset is a sentinel. Reverse-Z and tie sorting live in mesh.wgsl.
struct Region {
    rank: u32,
    base: u32,
    first: vec2u,
    end: vec2u,
}
@group(1) @binding(0) var<storage,read> directory: array<u32>;
@group(1) @binding(1) var<storage,read> regions: array<Region>;

struct Cursor {
    sample: vec3u,
    index: u32,
    end: u32,
    link: u32,
}

fn begin_sample(id: vec3u, head: u32) -> Cursor {
    let tile = id.xy / 16u;
    let i = 2u + tile.y * directory[1] + tile.x;
    return Cursor(id, directory[i], directory[i + 1u], head);
}

// One covered body or contour per instance, including in replay scans.
// The 16 px parent can overlap the region without this 8 px child.
fn next_cloud(c: ptr<function, Cursor>) -> Key {
    let id = (*c).sample;
    let child = id.xy / 8u;
    while (*c).index < (*c).end {
        let r = regions[(*c).index];
        (*c).index++;
        if any(child < r.first) || any(child >= r.end) { continue; }
        let h = sample_cloud(r, id);
        let depth = bitcast<f32>(h.x);
        if h.y != 0u && depth >= textureLoad(opaque, vec2i(id.xy), i32(id.z)) {
            return Key(depth, r.rank, h.y);
        }
    }
    return NO_KEY;
}

// Keep the uniform half fade from the stored control after selecting a surface.
fn faded(k: Key) -> vec4f {
    return vec4f(unpack4x8unorm(k.address).rgb, 1.) * 0.5;
}
