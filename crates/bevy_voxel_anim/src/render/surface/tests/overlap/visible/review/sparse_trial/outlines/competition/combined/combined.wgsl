// Plan 33. Each prepared entry is one owner's winning body OR line OR halo.
// The Plan 37 resolver sorts those samples and the hardware pane together.
@group(0) @binding(6) var<storage, read> entries: array<vec4u>;
struct Cursor { sample: u32, owner: u32, link: u32 }

fn begin_sample(id:vec3u, head:u32) -> Cursor {
    return Cursor((id.y * entries[0].x + id.x) * 4u + id.z, 0u, head);
}

fn next_key(it:ptr<function,Cursor>) -> Key {
    let count = entries[0].y;
    let wall = entries[1u + (*it).sample].x;
    while (*it).owner < count {
        let owner = (*it).owner;
        (*it).owner++;
        let address = 1u + (*it).sample + (owner+1u)*entries[0].z;
        let d = entries[address].x;
        if d != 0u && d >= wall { return Key(bitcast<f32>(d), owner, address); }
    }
    let link = (*it).link;
    if link == 0u { return NO_KEY; }
    (*it).link = pool[link-1u].next;
    return mesh_key(link, count);
}

fn colour(k:Key) -> vec4f {
    if k.draw >= entries[0].y { return pool[k.address].rgba; }
    let hit = entries[k.address];
    let a = bitcast<f32>(hit.z);
    return vec4f(unpack4x8unorm(hit.y).rgb * a, a);
}

@fragment
fn composite(@builtin(position) pos:vec4f, @builtin(sample_index) lane:u32) -> @location(0) vec4f {
    if atomicLoad(&tile.failed) != 0u { discard; }
    let p = vec2u(pos.xy);
    var head = 0u;
    if entries[0].w != 0u {
        let block = p.y/16u * (entries[0].x/16u) + p.x/16u;
        head = atomicLoad(&tile.heads[block*1024u + ((p.y%16u)*16u+p.x%16u)*4u + lane]);
    }
    let start = begin_sample(vec3u(p,lane), head);
    let bg = select(vec4f(0.), vec4f(0.,0.,0.,1.), entries[1u + start.sample].x != 0u);
    return over(ordered(start), bg);
}
