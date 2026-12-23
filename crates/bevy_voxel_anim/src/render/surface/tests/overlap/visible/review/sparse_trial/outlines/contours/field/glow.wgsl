// Plan 33 glow study. Keep the four original sample lanes separate.
// A single constant tint lets us filter just the scalar weight in linear
// light. Only the final composition uses the original full-resolution mask.
override SCALE: u32 = 1u;
override QUADRATIC: bool = false;

@compute @workgroup_size(16,16)
fn glow_seed(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= window.extent) { return; }
    let p = window.origin + id.xy*SCALE;
    // Conservative 2x2 reduction preserves thin features. Seed the whole
    // body so the blur sees a filled silhouette behind the opaque edge.
    var covered = false;
    for (var y=0u; y<SCALE; y++) {
        for (var x=0u; x<SCALE; x++) {
            covered = covered || field_covered(p+vec2<u32>(x,y),id.z);
        }
    }
    // Same grid as jump_seed, using field coordinates at either scale.
    let q = window.origin + id.xy;
    dest[field_index(id.xy,id.z)] = select(END,q.y*window.width+q.x,covered);
}

@compute @workgroup_size(16,16)
fn glow_jump(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= window.extent) { return; }
    let seed = jump_seed(id);
    let i = field_index(id.xy,id.z);
    if window.jump != 1u {
        dest[i] = seed;
        return;
    }
    // The last jump changes from discrete seed IDs to float weights.
    // Keep sigma and the cutoff in physical pixels at both resolutions.
    var weight = 0.;
    if seed != END {
        let q = vec2<u32>(seed % window.width,seed / window.width);
        let delta = vec2<f32>(window.origin+id.xy) - vec2<f32>(q);
        let d = length(delta)*f32(SCALE);
        // Keep the reduction and blur identical when comparing curves.
        if QUADRATIC {
            let factor = clamp(1. - (d - 1.)/16., 0., 1.);
            weight = factor*factor;
        } else {
            weight = exp(-0.5*d*d/36.)*(1.-smoothstep(12.,16.,d));
        }
    }
    dest[i] = bitcast<u32>(weight);
}

fn glow_read(p: vec2<u32>, lane: u32) -> f32 {
    if any(p >= window.extent) { return 0.; }
    return bitcast<f32>(prior_field[field_index(p,lane)]);
}

@compute @workgroup_size(16,16)
fn glow_blur(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= window.extent) { return; }
    let axis = select(vec2<u32>(0,1),vec2<u32>(1,0),window.jump == 0u);
    let v = glow_read(id.xy-axis,id.z) + 2.*glow_read(id.xy,id.z)
          + glow_read(id.xy+axis,id.z);
    dest[field_index(id.xy,id.z)] = bitcast<u32>(0.25*v);
}

@compute @workgroup_size(16,16)
fn glow_reconstruct(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= 2u*window.extent) { return; }
    // Manual bilinear taps on a storage buffer. Each output pixel centre
    // lies a quarter texel from its nearest input centre on each axis.
    let q = id.xy / 2u;
    let n = q + (id.xy % 2u)*2u - 1u;
    let v = 9.*glow_read(q,id.z) + 3.*glow_read(vec2<u32>(n.x,q.y),id.z)
          + 3.*glow_read(vec2<u32>(q.x,n.y),id.z) + glow_read(n,id.z);
    let i = (id.y*2u*window.extent.x+id.x)*LANES+id.z;
    dest[i] = bitcast<u32>(v/16.);
}
