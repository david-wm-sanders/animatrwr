// Test-only compact winner input to the mesh compositor. Keep the trial's
// binding numbers in a separate group. A single point page covers all jobs.
@group(1) @binding(2) var<storage, read> points: array<vec2u>;
@group(1) @binding(3) var<storage, read> centres: array<vec4f>;
@group(1) @binding(9) var<storage, read> jobs: array<Params>;
@group(1) @binding(11) var<storage, read> slots: array<u32>;
@group(1) @binding(13) var<storage, read> ordered_input: array<DepthOwner>;

// The winner directory uses 8 x 8 storage tiles, independently of the
// compositor's 16 x 16 scratch tiles.
const STORAGE_SIDE = 8u;

struct Cursor {
    id: vec3u,
    wall: f32,
    draw: u32,
    link: u32,
}

fn begin_sample(id: vec3u, head: u32) -> Cursor {
    // Reject the entire overlay before reading an unallocated winner tile.
    if slots[0] > arrayLength(&ordered_input) / tile_samples() {
        atomicStore(&tile.failed, 1u);
        return Cursor(id, 0., arrayLength(&jobs), 0u);
    }
    let wall = textureLoad(opaque, vec2i(id.xy), i32(id.z));
    return Cursor(id, wall, 0u, head);
}

// Visit each cloud once. Its independent surface has already been chosen,
// even if its contribution turns out to be fully transparent.
fn next_key(cursor: ptr<function, Cursor>) -> Key {
    let draws = arrayLength(&jobs);
    while (*cursor).draw < draws {
        let draw = (*cursor).draw;
        (*cursor).draw++;
        let hit = candidate_at((*cursor).id, draw, (*cursor).wall);
        if hit.draw != END { return Key(hit.depth, hit.draw, hit.index); }
    }

    // At equal depth, later clouds cover earlier clouds, then meshes cover
    // clouds in stable primitive order. Keep the same ordinals on replay.
    let link = (*cursor).link;
    if link == 0u { return NO_KEY; }
    (*cursor).link = pool[link - 1u].next;
    return mesh_key(link, draws);
}

fn colour(key: Key) -> vec4f {
    if key.draw >= arrayLength(&jobs) { return pool[key.address].rgba; }
    let w = shade(jobs[key.draw], ordered_input[key.address]);
    return compact_over(w, vec4f(0.));
}
