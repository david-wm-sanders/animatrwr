// Plan 33. Exhaustive disk reference for one cloud. The four lanes stay
// separate. A result is a row-major source pixel in the same lane or END.
// Reading the original winners avoids feeding an expanded edge back in.
struct ContourSettings {
    size: vec2<u32>,
    near_plane: f32,
    focal_pixels: f32,
    gap: f32,
    slope: f32,
    adaptive: u32,
    exterior: u32,
}
@group(0) @binding(12) var<uniform> settings: ContourSettings;

// An internal destination must have its own tile. For the exterior control
// keep a 10 px halo, including tiles outside the original instance bounds.
fn reachable(tile: vec2<u32>) -> bool {
    let r = jobs[0].rect;
    let reach = select(0u, 2u, settings.exterior != 0u);
    let first = max(max(tile, vec2<u32>(reach)) - reach, r.bounds.xy / STORAGE_SIDE);
    let last = min(tile + reach, (r.bounds.zw - 1u) / STORAGE_SIDE);
    for (var y = first.y; y <= last.y; y++) {
        for (var x = first.x; x <= last.x; x++) {
            if slots[tile_entry(r, vec2<u32>(x, y))] != END { return true; }
        }
    }
    return false;
}

fn contour_source(dst: vec3<u32>) -> u32 {
    let exterior = settings.exterior != 0u;
    let centre = candidate_at(dst, 0u, 0.);
    if (centre.draw == END) != exterior { return END; }
    // Infinite reverse-Z perspective. A valid zero depth is at infinity.
    let far_z = settings.near_plane / max(centre.depth, 1e-30);
    let radius = select(5, 10, exterior);
    var best = END;
    var best_d2 = radius * radius;
    var front = -1.;
    for (var y = -radius; y <= radius; y++) {
        for (var x = -radius; x <= radius; x++) {
            let d2 = x * x + y * y;
            if d2 == 0 || d2 > best_d2 { continue; }
            let p = vec2<i32>(dst.xy) + vec2<i32>(x, y);
            // candidate_at rejects wrapped negative coordinates and missing tiles.
            let source = candidate_at(vec3<u32>(vec2<u32>(p), dst.z), 0u, 0.);
            if source.draw == END { continue; }
            if !exterior {
                if source.depth <= centre.depth { continue; }
                let near_z = settings.near_plane / source.depth;
                let spacing = settings.focal_pixels / near_z;
                let distance = sqrt(f32(d2));
                // Allow one voxel of lateral travel before the optional
                // slope guard discounts gradual depth change across the disk.
                let rise = max(distance / spacing - 1., 0.) * settings.slope;
                if far_z - near_z < settings.gap + rise { continue; }
                if settings.adaptive != 0u && distance > clamp(0.2 * spacing, 1., 5.) { continue; }
            }
            // Nearest eligible seed, then frontmost, then first in row order.
            if d2 < best_d2 || source.depth > front {
                best = u32(p.y) * settings.size.x + u32(p.x);
                best_d2 = d2;
                front = source.depth;
            }
        }
    }
    return best;
}

@compute @workgroup_size(8, 8)
fn draw_contours(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= settings.size) { return; }
    var seeds = vec4<u32>(END);
    if reachable(id.xy / STORAGE_SIDE) {
        for (var lane = 0u; lane < LANES; lane++) {
            seeds[lane] = contour_source(vec3<u32>(id.xy, lane));
        }
    }
    output[id.y * settings.size.x + id.x] = seeds;
}
