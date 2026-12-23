// Adapt the dense Stage 5 main-only surfaces to Plan 33's tile directory.
// A clear scene and all draws in each tile keep this a correctness probe.
struct Candidate { draw:u32, depth:f32, color:u32 }
const END = 0xffffffffu;
const NONE = Candidate(END,0.,0u);
@group(0) @binding(0) var<storage,read> directory:array<u32>;
@group(0) @binding(1) var<storage,read> layers:array<vec2u>;
@group(0) @binding(2) var<storage,read_write> packed_output:array<vec2u>;
@group(0) @binding(3) var<uniform> extent:vec2u;

fn candidate_at(id:vec3u, draw:u32, background:f32)->Candidate {
    if any(id.xy>=extent) { return NONE; }
    let index=((draw*extent.y+id.y)*extent.x+id.x)*4u+id.z;
    let p=layers[index];
    let z=bitcast<f32>(p.x);
    if z<=background { return NONE; }
    return Candidate(draw,z,p.y);
}

fn blend_candidate(c:Candidate, background:vec4f)->vec4f {
    return unpack4x8unorm(c.color);
}
