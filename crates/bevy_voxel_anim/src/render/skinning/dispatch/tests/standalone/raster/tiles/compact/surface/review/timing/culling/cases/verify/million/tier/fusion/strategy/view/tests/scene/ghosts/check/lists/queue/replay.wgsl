// Untimed synthetic cursor for the compositor's actual ordered() function.
// Five consecutive ranks tie, including across the 4- and 8-key boundaries.
var<private> visits: u32;
var<private> comparisons: u32;
var<private> shaded: u32;
var<private> signature: u32;

struct Cursor {
    size: u32,
    i: u32,
    reverse: bool,
}
fn begin_sample(id: vec3u, head: u32) -> Cursor {
    return Cursor(id.x, 0u, id.y != 0u);
}
fn next_key(cursor: ptr<function, Cursor>) -> Key {
    let i = (*cursor).i;
    let n = (*cursor).size;
    if i == n { return NO_KEY; }
    visits++;
    (*cursor).i++;
    let rank = select(i, n - i - 1u, (*cursor).reverse);
    return Key(f32(rank / 5u) / 16., rank, rank);
}
fn colour(key: Key) -> vec4f {
    shaded++;
    signature = signature * 31u + key.draw + 1u;
    return vec4f(0.5);
}

@compute @workgroup_size(1)
fn probe(@builtin(workgroup_id) id: vec3u) {
    let result = ordered(begin_sample(id, 0u));
    let base = 2u * (id.x * 2u + id.y);
    output[base] = vec2u(visits, comparisons);
    output[base + 1u] = vec2u(shaded, signature);
}
