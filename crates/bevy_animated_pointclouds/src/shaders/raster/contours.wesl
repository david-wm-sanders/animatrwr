// One workgroup per actor, 16 x 16 screen block and MSAA sample.
// The halo addresses adjacent tiles of THIS actor only. Keep the
// colour with the source depth until all pages reach resolve_screen.
import bevy_animated_pointclouds::shaders::raster::atlas::{Region, regions, opaque, region_bin};
import bevy_animated_pointclouds::shaders::raster::candidate::{points, body_colour};
import bevy_animated_pointclouds::shaders::raster::compact::Header;
import bevy_animated_pointclouds::shaders::common::colour::linear_rgba8;

// Linear RGB for Standard and Enhanced creases. Exterior ink supplies
// the visibility and opacity, but its tint stays on the silhouette.
const INTERIOR_CONTOUR_COLOUR: vec3<f32> = vec3<f32>(0.);

struct Paint {
    width: f32,
    near: f32,
    ink: u32,
    // The live Standard views have no glow. Reuse that word per actor.
    @if(VIEW_BATCH) crease_strength: f32,
    @if(!VIEW_BATCH) glow: u32,
    saved_and_palette: u32,
}
// Workgroup origin in the view, followed by the full view size in pixels.
struct ContourWindow {
    rect: vec4<u32>,
    @if(VIEW_BATCH) page: vec4<u32>,
}
@group(0) @binding(0) var<uniform> window: ContourWindow;
@if(VIEW_BATCH && !HARDWARE) @group(0) @binding(1) var<storage, read> sources: array<vec2<u32>>;
@if(!VIEW_BATCH) @group(0) @binding(1) var<storage, read> jobs: array<vec4<u32>>;
@group(0) @binding(3) var<storage, read> paint: array<Paint>;
// Hardware Standard reads MSAA attachments directly. Its producer
// has no candidate table, tile headers or compute projection buffers.
@if(HARDWARE) @group(0) @binding(1) var owner_tex: texture_multisampled_2d<u32>;
@if(HARDWARE) @group(0) @binding(2) var colour_tex: texture_multisampled_2d<u32>;
@if(HARDWARE) @group(0) @binding(4) var voxel_depth: texture_depth_multisampled_2d;
@if(HARDWARE) @group(0) @binding(6) var scene_depth: texture_depth_multisampled_2d;
@if(!HARDWARE) @group(0) @binding(4) var<storage, read> hits: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read_write> saved: array<vec2<u32>>;

// 8D.3.7A. All four sample planes share the same candidate lists.
// The 24 px neighbourhood reaches at most one 8 px tile beyond each
// side of the central 2 x 2 tiles. A wrapped negative index fails the
// extent check before it can address another actor or a previous page.
@if(REJECT_EMPTY || BUILD_LIST) @group(0) @binding(6) var<storage, read> bins: array<Header>;
@if(REJECT_EMPTY || BUILD_LIST)
fn row_count(row: Region, block: vec2<u32>, i: u32) -> u32 {
    let y = block.y * 2u + i - 1u;
    var occupied = 0u;
    if y < row.extent.y {
        for (var j = 0u; j < 4u; j++) {
            let x = block.x * 2u + j - 1u;
            if x < row.extent.x {
                @if(!FOUR_PX) occupied |= bins[row.base + y * row.extent.x + x].count;
                // The regional header is also valid on recovery, even if
                // the scatter had to store its IDs in the shared list.
                @if(REGIONAL) occupied |= bins[region_bin(row.extent, vec2<u32>(x, y))].count;
                // An 8 px surface tile is empty only if all four bins are empty.
                @if(FOUR_PX) {
                    let first = (row.base + y * row.extent.x) * 4u + x * 2u;
                    let next = first + row.extent.x * 2u;
                    occupied |= bins[first].count | bins[first + 1u].count
                        | bins[next].count | bins[next + 1u].count;
                }
            }
        }
    }
    return occupied;
}

@if(REJECT_EMPTY) var<workgroup> nearby: array<u32, 4>;
@if(REJECT_EMPTY)
fn empty_block(row: Region, block: vec2<u32>, thread: u32) -> bool {
    if thread < 4u { nearby[thread] = row_count(row, block, thread); }
    // One uniform branch for the whole group before the depth barriers.
    @if(SINGLE_VIEW && !REGIONAL) if thread == 0u { nearby[0] |= bins[row.extent.x * row.extent.y].count; }
    @if(REGIONAL) if thread == 0u { nearby[0] |= bins[arrayLength(&bins) - 1u].count; }
    let rows = workgroupUniformLoad(&nearby);
    return (rows[0] | rows[1] | rows[2] | rows[3]) == 0u;
}

// 8D.3.7B. One invocation per candidate block, independent of MSAA.
// X of the indirect arguments doubles as the append cursor. The host
// bounds the total possible blocks and fixes Y = 4 lanes and Z = 1.
@if(BUILD_LIST) @group(0) @binding(7) var<storage, read_write> queue: array<vec2<u32>>;
@if(BUILD_LIST) @group(0) @binding(8) var<storage, read_write> count: atomic<u32>;
@if(BUILD_LIST)
fn occupied_block(id: vec3<u32>) -> bool {
    let row = regions[id.z];
    if any(id.xy * 2u >= row.extent) { return false; }
    for (var i = 0u; i < 4u; i++) {
        if row_count(row, id.xy, i) != 0u { return true; }
    }
    return false;
}

@if(BUILD_LIST) @compute @workgroup_size(8, 8)
fn list_blocks(@builtin(global_invocation_id) id: vec3<u32>,
               @if(WAVE_LIST) @builtin(local_invocation_index) local: u32) {
    let keep = occupied_block(id);
    let entry = vec2<u32>(id.z, id.x | (id.y << 16u));
    @if(!WAVE_LIST) {
        if keep { queue[atomicAdd(&count, 1u)] = entry; }
    }
    @if(WAVE_LIST) {
        // A padded lane may lead the reservation. It must reach every vote.
        let n = subgroupAdd(u32(keep));
        let slot = subgroupExclusiveAdd(u32(keep));
        let leader = subgroupBroadcastFirst(local);
        var start = 0u;
        if local == leader && n != 0u { start = atomicAdd(&count, n); }
        let base = subgroupBroadcastFirst(start);
        if keep { queue[base + slot] = entry; }
    }
}

// A separate pass makes the list readable and the counter indirect.
// Restore the same page-local coordinates as the dense dispatch.
@if(COMPACT) @group(0) @binding(7) var<storage, read> active_blocks: array<vec2<u32>>;

fn address(row: Region, p: vec2<u32>, lane: u32) -> u32 {
    let cell = p / 8u;
    let tile = row.base + cell.y * row.extent.x + cell.x;
    return tile * 256u + ((p.y % 8u) * 8u + p.x % 8u) * 4u + lane;
}

// Raw depth and neighbours stay in viewport space. Only the destination
// changes. The rounded dispatch can extend beyond either edge of a page.
// Wrapped negative tile coordinates fail the same bounds check.
fn store_sample(pixel: vec2<u32>, full: u32, value: vec2<u32>) {
    @if(VIEW_BATCH) {
        let page = window.page;
        if page.z != 0u {
            let tile = pixel / 8u - page.xy;
            let extent = vec2<u32>(page.z & 65535u, page.z >> 16u);
            if all(tile < extent) {
                saved[page.w + (tile.y * extent.x + tile.x) * 256u + full % 256u] = value;
            }
            return;
        }
    }
    saved[full] = value;
}

var<workgroup> depths: array<f32, 576>;
// An exterior sample has no body. Preserve the owner of the nearest
// valid ink source, breaking equal-distance ties by depth, then rank.
@if(VIEW_BATCH) var<workgroup> owners: array<u32, 576>;
@if(VIEW_BATCH) var<private> ink_depth: f32;
// Exterior ink follows the winning surface's opacity. A height sweep has
// a private surface, so equal-depth seeds always belong to the same draw.
@if(POINT_EFFECTS) var<workgroup> surface_alpha: array<f32, 576>;
@if(POINT_EFFECTS) var<private> ink_alpha: f32;
@if(VIEW_BATCH) var<private> ink_owner: u32;
@if(GLOW) var<workgroup> blurred: array<vec2<f32>, 96>;

// One horizontal [1, 4, 6, 4, 1]/16 blur of 2x2 coverage blocks. Keep the
// closest contributing depth to reject glow behind opaque scenery.
@if(GLOW)
fn horizontal(i: u32) -> vec2<f32> {
    let start = (i / 8u) * 48u + (i % 8u) * 2u;
    var result = vec2<f32>(0.);
    for (var j = 0u; j < 5u; j++) {
        let k = start + 2u*j;
        let d = vec4<f32>(depths[k], depths[k+1u], depths[k+24u], depths[k+25u]);
        let weight = array<f32, 5>(1., 4., 6., 4., 1.)[j];
        result.x += dot(sign(d), vec4<f32>(weight/64.));
        result.y = max(result.y, max(max(d.x, d.y), max(d.z, d.w)));
    }
    return result;
}

// 7B. A ring consists of four or eight neighbours at one squared distance.
// Address opposite pairs in the 24-wide patch. Filter before taking the
// maximum so a failed separation test cannot hide another valid source.
@if(RINGS)
fn ring4(i: i32, a: i32, b: i32, z: f32, wall: f32, near: f32) -> f32 {
    let s = vec4<f32>(depths[i-a], depths[i+a], depths[i-b], depths[i+b]);
    var valid = (s > vec4<f32>(z)) & (s >= vec4<f32>(wall));
    @if(VIEW_BATCH) let ids = vec4<u32>(owners[i-a], owners[i+a], owners[i-b], owners[i+b]);
    if z > 0. {
        // Only the same character can make an interior crease.
        @if(VIEW_BATCH) valid = valid & (ids == vec4<u32>(owners[i]));
        valid = valid & (near * (s - vec4<f32>(z)) >= (2.5 * z) * s);
    }
    let d = select(vec4<f32>(0.), s, valid);
    let front = max(max(d.x, d.y), max(d.z, d.w));
    @if(VIEW_BATCH) if front > 0. && front >= ink_depth {
        let v = select(vec4<u32>(0u), ids, d == vec4<f32>(front));
        let owner = max(max(v.x, v.y), max(v.z, v.w));
        ink_owner = select(owner, max(owner, ink_owner), front == ink_depth);
        @if(POINT_EFFECTS) {
            let opacity = vec4<f32>(surface_alpha[i-a], surface_alpha[i+a],
                                    surface_alpha[i-b], surface_alpha[i+b]);
            let mask = select(vec4<f32>(0.), opacity, d == vec4<f32>(front));
            let strength = max(max(mask.x, mask.y), max(mask.z, mask.w));
            ink_alpha = select(strength, max(strength, ink_alpha), front == ink_depth);
        }
        ink_depth = front;
    }
    return front;
}

// Opaque presentation replaces colour AND depth. Give the fractional
// shell a stable subset of the four samples, claiming opposite lanes first.
// Keep character opacity separate for the later private fade pass.
@if(VIEW_BATCH)
fn covers(brush: Paint, d2: i32, lane: u32) -> bool {
    let threshold = array<f32, 4>(0.125, 0.625, 0.875, 0.375)[lane];
    let line = clamp(brush.width + 1. - ceil(sqrt(f32(d2))), 0., 1.);
    return line * f32(brush.ink >> 24u) >= threshold * 255.;
}

// Plan 33 square internal shells and Euclidean outer shells. Discard
// neighbours behind the destination wall BEFORE picking the nearest.
struct Painted { colour: vec4<f32>, depth: f32, }
fn surface(centre: i32, wall: f32, style: Paint, hit: vec2<u32>, actor: u32, lane: u32) -> Painted {
    let z = depths[centre];
    let inside = z > 0.;
    @if(!RINGS) let r = select(4, 2, inside);
    var best = 17;
    var source = 0.;
    @if(!RINGS) for (var y = -r; y <= r; y++) {
        for (var x = -r; x <= r; x++) {
            let d2 = x*x+y*y;
            if d2 == 0 || d2 > 16 || d2 > best { continue; }
            let src = depths[centre+y*24+x];
            if src <= z || src < wall || (d2 == best && src <= source) { continue; }
            if inside && style.near*(src-z) < 2.5*z*src { continue; }
            best = d2;
            source = src;
        }
    }
    @if(RINGS) {
        // Complete each equal-distance ring before stopping. The square
        // 5x5 interior ends at d²=8. Only exterior pixels reach d²=16.
        let n = style.near;
        source = ring4(centre, 1, 24, z, wall, n);
        if source > 0. { best = 1; }
        if best == 17 {
            source = ring4(centre, 23, 25, z, wall, n);
            if source > 0. { best = 2; }
        }
        if best == 17 {
            source = ring4(centre, 2, 48, z, wall, n);
            if source > 0. { best = 4; }
        }
        if best == 17 {
            source = max(ring4(centre, 22, 26, z, wall, n), ring4(centre, 47, 49, z, wall, n));
            if source > 0. { best = 5; }
        }
        if best == 17 {
            source = ring4(centre, 46, 50, z, wall, n);
            if source > 0. { best = 8; }
        }
        if !inside && best == 17 {
            source = ring4(centre, 3, 72, z, wall, n);
            if source > 0. { best = 9; }
        }
        if !inside && best == 17 {
            source = max(ring4(centre, 21, 27, z, wall, n), ring4(centre, 71, 73, z, wall, n));
            if source > 0. { best = 10; }
        }
        if !inside && best == 17 {
            source = max(ring4(centre, 45, 51, z, wall, n), ring4(centre, 70, 74, z, wall, n));
            if source > 0. { best = 13; }
        }
        if !inside && best == 17 {
            source = ring4(centre, 4, 96, z, wall, n);
            if source > 0. { best = 16; }
        }
    }
    var brush = style;
    @if(VIEW_BATCH) if ink_owner != 0u {
        brush = paint[ink_owner-1u];
    }
    var ink = linear_rgba8(brush.ink);
    if inside {
        // Filtered winners carry a point ID. Apply the same palette as
        // projection when recovering the body colour for internal lines.
        @if(!VIEW_BATCH) let point = points[jobs[actor].x+((hit.y-1u)>>1u)];
        @if(!VIEW_BATCH) let body = linear_rgba8(body_colour(point, (style.saved_and_palette >> 31u) != 0u));
        @if(HARDWARE) let body = linear_rgba8(hit.y);
        @if(VIEW_BATCH && !HARDWARE) let body = linear_rgba8(sources[(hit.y-1u)>>1u].y);
        let shell = select(2., 1., best <= 2);
        let line = select(0., clamp(brush.width*0.5+1.-shell, 0., 1.), best <= 8);
        @if(VIEW_BATCH) ink.a *= brush.crease_strength;
        return Painted(vec4<f32>(mix(body.rgb, INTERIOR_CONTOUR_COLOUR, ink.a*line), body.a), z);
    }
    @if(VIEW_BATCH) ink.a = select(0., 1., covers(brush, best, lane));
    @if(POINT_EFFECTS) ink.a *= ink_alpha;
    @if(!VIEW_BATCH) ink.a *= clamp(brush.width+1.-ceil(sqrt(f32(best))), 0., 1.);
    return Painted(ink, select(0., source, ink.a > 0.));
}

// The nearest ring is sufficient within a silhouette. Where silhouettes
// overlap, another character's exterior can cover either a body or ink.
// Test its actual width before letting its reverse-Z depth win.
@if(VIEW_BATCH)
fn foreground_ink(centre: i32, wall: f32, base: Painted, lane: u32) -> Painted {
    let body = owners[centre];
    let owner = select(ink_owner, body, body != 0u);
    // Publish the final owner even when no neighbouring ring wins.
    ink_owner = owner;
    if owner == 0u || arrayLength(&paint) == 1u { return base; }

    var front = 0u;
    var depth = base.depth;
    for (var y = -4; y <= 4; y++) {
        for (var x = -4; x <= 4; x++) {
            let d2 = x*x+y*y;
            if d2 > 16 { continue; }
            let i = centre + y*24 + x;
            let other = owners[i];
            let z = depths[i];
            if other == 0u || other == owner || z <= base.depth || z < wall { continue; }
            if !covers(paint[other-1u], d2, lane) { continue; }
            if z > depth || (z == depth && other > front) {
                front = other;
                depth = z;
            }
        }
    }
    if front == 0u { return base; }
    ink_owner = front;
    let ink = linear_rgba8(paint[front-1u].ink);
    return Painted(vec4<f32>(ink.rgb, 1.), depth);
}

@compute @workgroup_size(16, 16)
fn contours(@builtin(workgroup_id) dispatched: vec3<u32>,
            @if(VIEW_BATCH && !COMPACT) @builtin(num_workgroups) grid: vec3<u32>,
            @builtin(local_invocation_id) local: vec3<u32>,
            @builtin(local_invocation_index) thread: u32) {
    // Keep full-view coordinates for halo reads and empty-block checks.
    // Only store_sample translates into an actor-local output page.
    let size = window.rect.zw;
    var group = vec3<u32>(dispatched.xy + window.rect.xy, dispatched.z);
    // Dense Standard windows pack the sample into the low two X bits. Decode
    // before checking the block's bins, so all four groups test the same halo.
    @if(VIEW_BATCH && !COMPACT) if grid.z == 1u {
        let block = vec2<u32>(dispatched.x / 4u, dispatched.y);
        group = vec3<u32>(block + window.rect.xy, dispatched.x % 4u);
    }
    @if(COMPACT) {
        let entry = active_blocks[dispatched.x];
        group = vec3<u32>(entry.y & 65535u, entry.y >> 16u, entry.x*4u + dispatched.y);
    }
    @if(HARDWARE) let row = Region(vec2<u32>(0u), (size+7u)/8u, 0u, 0u, 0u, 0u);
    @if(!HARDWARE) let row = regions[group.z/4u];
    let lane = group.z%4u;
    // Raw winners use surface_key's empty depth. Resolved colour records
    // use zero depth and transparent black, including early clears.
    @if(RAW_STORE) let clear_sample = vec2<u32>(bitcast<u32>(-1.), 0u);
    @if(!RAW_STORE) let clear_sample = vec2<u32>(0u);
    let start = group.xy*16u;
    if any(start >= row.extent*8u) { return; }
    @if(REJECT_EMPTY) if empty_block(row, group.xy, thread) {
        // Saved tiles are reused. Clear only valid destinations, including
        // the partial block on an odd-sized actor rectangle.
        let p = start + local.xy;
        if all(p < row.extent * 8u) {
            let dst = (paint[row.actor].saved_and_palette & 0xffffffu) * 256u + address(row, p, lane);
            store_sample(p, dst, clear_sample);
        }
        return;
    }
    // 7A controls leave all addressing and early clears in place.
    @if(!RAW_STORE && !BODY_ONLY)
    for (var i = thread; i < 576u; i += 256u) {
        let p = start+vec2<u32>(i%24u, i/24u)-4u;
        var z = 0.;
        @if(VIEW_BATCH) owners[i] = 0u;
        @if(POINT_EFFECTS) surface_alpha[i] = 0.;
        @if(HARDWARE) if all(p < size) {
            let pos = vec2<i32>(p);
            let sample = i32(lane);
            let candidate = textureLoad(voxel_depth, pos, sample);
            if candidate > 0. && candidate >= textureLoad(scene_depth, pos, sample) {
                z = candidate;
                owners[i] = textureLoad(owner_tex, pos, sample).x >> 16u;
            }
        }
        @if(!HARDWARE) if all(p < row.extent*8u) {
            let sample_hit = hits[address(row, p, lane)];
            z = max(0., bitcast<f32>(sample_hit.x));
            // Use a one-based draw ID so adjacent voxels share one owner.
            @if(VIEW_BATCH) if sample_hit.y != 0u {
                let source = sources[(sample_hit.y - 1u) >> 1u];
                owners[i] = source.x + 1u;
                @if(POINT_EFFECTS) surface_alpha[i] = f32(source.y >> 24u) / 255.;
            }
        }
        depths[i] = z;
    }
    @if(!RAW_STORE && !BODY_ONLY) workgroupBarrier();
    @if(GLOW) if thread < 96u { blurred[thread] = horizontal(thread); }
    @if(GLOW) workgroupBarrier();

    let pixel = start+local.xy;
    if any(pixel >= row.extent*8u) { return; }
    let style = paint[row.actor];
    let index = address(row, pixel, lane);
    let dest = (style.saved_and_palette & 0xffffffu)*256u+index;
    let screen = row.origin*8u+pixel;
    if any(screen >= size) { store_sample(pixel, dest, clear_sample); return; }
    let centre = i32((local.y+4u)*24u+local.x+4u);
    @if(HARDWARE) let hit = vec2<u32>(0u, textureLoad(colour_tex, vec2<i32>(pixel), i32(lane)).x);
    @if(!HARDWARE) let hit = hits[index];
    @if(RAW_STORE) store_sample(pixel, dest, hit);
    @if(BODY_ONLY || STAGED_BODY) {
        // The two body controls must produce identical RGBA samples.
        // Consume the staged centre so the compiler cannot drop the patch.
        @if(BODY_ONLY) let depth = bitcast<u32>(max(0., bitcast<f32>(hit.x)));
        @if(STAGED_BODY) let depth = bitcast<u32>(depths[centre]);
        var rgba = 0u;
        if hit.y != 0u {
            let point = points[jobs[row.actor].x+((hit.y-1u)>>1u)];
            rgba = body_colour(point, (style.saved_and_palette >> 31u) != 0u);
        }
        store_sample(pixel, dest, vec2<u32>(depth, rgba));
    }
    @if(!RAW_STORE && !BODY_ONLY && !STAGED_BODY) {
        @if(HARDWARE) let wall = textureLoad(scene_depth, vec2<i32>(pixel), i32(lane));
        @if(!HARDWARE) let wall = bitcast<f32>(opaque[(screen.y*size.x+screen.x)*4u+lane]);
        var line = surface(centre, wall, style, hit, row.actor, lane);
        @if(VIEW_BATCH) line = foreground_ink(centre, wall, line, lane);
        var colour = line.colour;
        var z = line.depth;
        @if(GLOW) if depths[centre] == 0. {
            let base = (local.y/2u)*8u+local.x/2u;
            var sum = 0.;
            var front = 0.;
            for (var j = 0u;j < 5u;j++) {
                let value = blurred[base+j*8u];
                sum += value.x*array<f32, 5>(1., 4., 6., 4., 1.)[j]/16.;
                front = max(front, value.y);
            }
            let halo = linear_rgba8(style.glow);
            let extra = (1.-colour.a)*halo.a*min(1., sum*3.);
            if extra > 0. && front >= wall {
                let alpha = colour.a+extra;
                colour = vec4<f32>((colour.rgb*colour.a+halo.rgb*extra)/alpha, alpha);
                if z == 0. { z = front; }
            }
        }
        let packed = pack4x8unorm(colour);
        // [0,1] reverse-Z floats leave bits 30 and 31 free. Carry the
        // selection tag of the final body or ink without changing RGBA.
        var depth_word = bitcast<u32>(z);
        @if(VIEW_BATCH) if ink_owner != 0u && z > 0. {
            depth_word |= paint[ink_owner-1u].saved_and_palette & 0xc0000000u;
        }
        store_sample(pixel, dest, vec2<u32>(depth_word, select(0u, packed, packed >= 0x1000000u)));
    }
}
