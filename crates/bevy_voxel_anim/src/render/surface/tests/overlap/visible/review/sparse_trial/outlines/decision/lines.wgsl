// Stage 10. Reproduce the opaque black-line comparison in distance.rs.
// Each workgroup follows one 16x16 tile and MSAA lane. It sees every
// overlapping owner, even when two would suffice for an optional glow.
override LEGACY_GAP: bool = false;
override INNER: bool = true;
override OUTER: bool = true;
var<workgroup> span: vec2u;
var<workgroup> depths24: array<f32, 576>;

fn ink(local: vec2u, near_z: f32, outer_px: f32, front: f32) -> f32 {
    let centre = (local.y+4u)*24u + local.x+4u;
    let z = depths24[centre];
    let inside = z > 0.;
    if (inside && !INNER) || (!inside && !OUTER) { return 0.; }
    let r = select(4,2,inside);
    var best = 17;
    var source = 0.;
    for (var y = -r; y<=r; y++) {
        for (var x = -r; x<=r; x++) {
            let d2 = x*x + y*y;
            if d2 == 0 || d2 > 16 || d2 > best { continue; }
            let src = depths24[u32(i32(centre) + y*24+x)];
            if src <= z || (d2 == best && src <= source) { continue; }
            // Compare the view-space gap without subtracting two large
            // rounded camera distances. Both reverse depths are positive.
            if inside {
                if LEGACY_GAP {
                    if near_z/z - near_z/src < 2.5 { continue; }
                } else if near_z*(src-z) < 2.5*z*src { continue; }
            }
            best = d2;
            source = src;
        }
    }
    // A nearer foreground body hides this line. For the opaque review
    // only black contributions survive, so their transmittances multiply.
    if source <= front { return 0.; }
    let shell = select(ceil(sqrt(f32(best))),select(2.,1.,best<=2),inside);
    let width = select(outer_px,outer_px*0.5,inside);
    return clamp(width+1.-shell,0.,1.);
}

@compute @workgroup_size(16,16)
fn contour_view(@builtin(global_invocation_id) id: vec3u,
                @builtin(local_invocation_index) thread: u32,
                @builtin(workgroup_id) group: vec3u) {
    let size = textureDimensions(scene);
    let cols = (size.x+15u)/16u;
    let tile = group.y*cols + group.x;
    if thread == 0u { span = vec2u(directory[tile],directory[tile+1u]); }
    let range = workgroupUniformLoad(&span);
    let style_base = directory[cols*((size.y+15u)/16u)];
    let near_z = bitcast<f32>(directory[style_base]);
    var body = NONE;
    for (var j=range.x; j<range.y; j++) {
        let c = candidate_at(id,directory[j],0.);
        if c.draw!=END && c.depth >= body.depth { body=c; }
    }
    var transmission = 1.;
    let front = max(0.,body.depth);
    for (var j=range.x; j<range.y; j++) {
        let draw = directory[j];
        let start = group.xy*16u-4u;
        for (var i=thread; i<576u; i+=256u) {
            let p = start + vec2u(i%24u,i/24u);
            depths24[i] = max(0.,candidate_at(vec3u(p,id.z),draw,0.).depth);
        }
        workgroupBarrier();
        let width = bitcast<f32>(directory[style_base+1u+draw]);
        transmission *= 1.-ink(id.xy%16u,near_z,width,front);
        workgroupBarrier();
    }
    if any(id.xy>=size) { return; }
    var colour = vec4f(0.);
    if body.draw!=END { colour = blend_candidate(body,colour); }
    colour = colour*transmission + vec4f(0.,0.,0.,1.-transmission);
    let index = (id.y*size.x+id.x)*4u+id.z;
    packed_output[index] = vec2u(pack2x16float(colour.rg),pack2x16float(colour.ba));
}
