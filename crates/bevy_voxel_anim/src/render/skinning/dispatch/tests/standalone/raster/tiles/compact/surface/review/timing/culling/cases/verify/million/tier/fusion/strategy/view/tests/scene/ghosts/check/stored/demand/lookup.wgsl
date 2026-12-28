// F.3. One immutable projection and one set of bins per cloud.
// Offsets into input_words are in u32s. A zero sums pointer denotes
// absolute headers. No sample pages are bound to the compositor.
// Mirror the shared raster/contours.wesl colour for on-demand comparisons.
const INTERIOR_CONTOUR_COLOUR: vec3f = vec3f(0.);

struct Cloud {
    records: u32, heads: u32, sums: u32, ids: u32, paint: u32,
}
fn cloud_at(rank: u32) -> Cloud {
    let i = rank * 5u;
    return Cloud(input_words[i], input_words[i+1u], input_words[i+2u],
                 input_words[i+3u], input_words[i+4u]);
}

// Match footprint.wesl and atlas.wesl. All producers in this trial
// cover the full target with 8 px, main-only bins.
const locations = array<vec2u,4>(
    vec2u(96,32), vec2u(224,96), vec2u(32,160), vec2u(160,224));
struct Hit { z: u32, owner: u32, rgba: u32, }
var<private> work: vec4u;
// Untimed counters. Centre hits, neighbour hits, filled entries and
// candidates visited by the fill. Two masks track shared depth reads.
var<private> cache_work: vec4u;
var<private> used_low: vec4u;
var<private> used_high: vec4u;

fn body(row: Cloud, id: vec3u) -> Hit {
    let cell = id.xy / 8u;
    let tile_id = cell.y * ((view_size().x + 7u) / 8u) + cell.x;
    let header = row.heads + tile_id * 2u;
    let n = input_words[header+1u];
    if n == 0u { return Hit(); }
    var start = row.ids + input_words[header];
    if row.sums != 0u { start += input_words[row.sums + tile_id/256u]; }
    let p = id.xy * 256u + locations[id.z];
    var best = Hit();
    if TRACE_WORK { work.x += n; }
    for (var i=0u; i<n; i++) {
        let rank = input_words[start+i];
        let j = row.records + 6u * rank;
        let z = input_words[j+4u];
        let owner = 1u + 2u * rank;
        if z < best.z || (z == best.z && owner <= best.owner) { continue; }
        let lo = vec2u(input_words[j],input_words[j+1u]);
        let hi = vec2u(input_words[j+2u],input_words[j+3u]);
        if all(p >= lo) && all(p < hi) {
            best = Hit(z,owner,input_words[j+5u]);
        }
    }
    // Compare after selection. Transparent winners still hide the interior.
    if best.owner != 0u && best.z < wall_at(id) { return Hit(); }
    return best;
}

// Standard's square internal and circular external searches. Each neighbour
// uses its own bin and opaque sample, even across a composition batch edge.
// Equal-distance neighbours compete on reverse-Z depth.
fn standard(row: Cloud, id: vec3u, centre: Hit) -> vec2u {
    let z = bitcast<f32>(centre.z);
    let inside = z > 0.;
    let width = bitcast<f32>(input_words[row.paint]);
    let near = bitcast<f32>(input_words[row.paint+1u]);
    let ink = unpack4x8unorm(input_words[row.paint+2u]);
    let wall = wall_at(id);
    let radius = select(4, 2, inside);
    var best = 17;
    var source = 0u;
    for (var y = -radius; y <= radius; y++) {
        for (var x = -radius; x <= radius; x++) {
            let d = x*x+y*y;
            if d == 0 || d > 16 || d > best { continue; }
            let xy = id.xy + vec2u(vec2i(x,y));
            if any(xy >= view_size()) { continue; }
            if TRACE_WORK { work.z++; }
            let other = neighbour_depth(row, id, xy);
            if other <= centre.z || other < wall || (d == best && other <= source) { continue; }
            let s = bitcast<f32>(other);
            if inside && near*(s-z) < 2.5*z*s { continue; }
            best = d;
            source = other;
        }
    }
    var depth = centre.z;
    var rgba = unpack4x8unorm(centre.rgba);
    if inside {
        let shell = select(2., 1., best <= 2);
        let line = select(0., clamp(width*0.5+1.-shell,0.,1.), best <= 8);
        rgba = vec4f(mix(rgba.rgb, INTERIOR_CONTOUR_COLOUR, ink.a*line), rgba.a);
    } else {
        let line = clamp(width+1.-ceil(sqrt(f32(best))),0.,1.);
        rgba = vec4f(ink.rgb,ink.a*line);
        depth = select(0u,source,rgba.a > 0.);
    }
    let packed = pack4x8unorm(rgba);
    return vec2u(depth,select(0u,packed,packed >= 0x1000000u));
}
