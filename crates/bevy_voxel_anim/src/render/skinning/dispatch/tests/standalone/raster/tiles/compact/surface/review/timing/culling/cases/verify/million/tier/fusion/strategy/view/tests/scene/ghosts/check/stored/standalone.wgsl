// No mesh participation. Use the same eight-key sort and exact replay
// without binding a mesh pool or synthesising any glass.
fn next_key(c: ptr<function, Cursor>) -> Key { return next_cloud(c); }
fn colour(k: Key) -> vec4f { return faded(k); }

@fragment
fn pair(@builtin(position) p: vec4f, @builtin(sample_index) lane: u32) -> @location(0) vec4f {
    return ordered(begin_sample(vec3u(vec2u(p.xy), lane), 0u));
}
