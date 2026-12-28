// Plan 38. One output row per invocation, including lanes with no live
// point. Vary the workgroup width independently of the hardware wave.
const WIDTH = 128u;
struct Report {
    identity: vec4<u32>, // local index, lane, width, leader's local index
    votes: vec4<u32>,    // executing, live, any, all
    scan: vec4<u32>,     // exclusive count, elected, last local, OR
    address: vec4<u32>,  // count and rank for this address, ballot count, group total
    winner: vec4<u32>,   // high/low pair and optional native 64-bit result
}
@group(0) @binding(0) var<storage, read_write> reports: array<Report>;
var<workgroup> totals: array<u32, WIDTH>;
@if(BARRIER) var<workgroup> exchange: array<u32, WIDTH>;

// Groups 0..WIDTH sweep every tail length. The final group has holes.
fn live_at(group: u32, index: u32) -> bool {
    return select((index < group), index % 3u == 1u, (group > WIDTH));
}

@compute @workgroup_size(WIDTH)
fn probe(@builtin(workgroup_id) group: vec3<u32>,
         @builtin(local_invocation_index) local: u32,
         @if(WAVE) @builtin(subgroup_invocation_id) lane: u32,
         @if(WAVE) @builtin(subgroup_size) width: u32) {
    let live = live_at(group.x, local);
    let flag = u32(live);
    let dest = local % 4u;
    let bit = select(0u, 1u << (local % 32u), live);
    // Deliberate ties. The greatest local rank need not win.
    let high = select(0u, 0x80000000u + local % 3u, live);
    let low = select(0u, local + 1u, live);
    var row: Report;

    @if(WAVE) {
        let leader = subgroupBroadcastFirst(local);
        let last = subgroupMax(lane);
        let n = subgroupAdd(flag);
        let before = subgroupExclusiveAdd(flag);
        let bits = countOneBits(subgroupBallot(live));
        row.identity = vec4(local, lane, width, leader);
        row.votes = vec4(subgroupAdd(1u), n, u32(subgroupAny(live)), u32(subgroupAll(live)));
        row.scan = vec4(before, u32(live && before == 0u), subgroupShuffle(local, last), subgroupOr(bit));
        row.address.z = bits.x + bits.y + bits.z + bits.w;

        // Emulate four address partitions with uniform collectives.
        for (var key = 0u; key < 4u; key++) {
            let hit = u32(live && dest == key);
            let count = subgroupAdd(hit);
            let rank = subgroupExclusiveAdd(hit);
            if dest == key {
                row.address.x = count;
                row.address.y = rank;
            }
        }
        let depth = subgroupMax(high);
        row.winner.x = depth;
        row.winner.y = subgroupMax(select(0u, low, high == depth));
        @if(WIDE) {
            let best = subgroupMax((u64(high) << 32u) | u64(low));
            row.winner.z = u32(best >> 32u);
            row.winner.w = u32(best);
        }
        @if(BARRIER) {
            exchange[local] = local + 1u;
            subgroupBarrier();
            row.identity.w = exchange[leader] - 1u;
        }
    }
    // Portable reference treats the whole workgroup as one logical group.
    @if(!WAVE) {
        row.identity = vec4(local, local, WIDTH, 0u);
        row.votes.x = WIDTH;
        row.scan.z = WIDTH - 1u;
        for (var i = 0u; i < WIDTH; i++) {
            if live_at(group.x, i) {
                row.votes.y++;
                row.scan.x += u32(i < local);
                row.scan.w |= 1u << (i % 32u);
                if i % 4u == dest {
                    row.address.x++;
                    row.address.y += u32(i < local);
                }
                let depth = 0x80000000u + i % 3u;
                if depth >= row.winner.x {
                    row.winner.x = depth;
                    row.winner.y = i + 1u;
                }
            }
        }
        row.votes.z = u32(row.votes.y > 0u);
        row.votes.w = u32(row.votes.y == WIDTH);
        row.scan.y = u32(live && row.scan.x == 0u);
        row.address.z = row.votes.y;
    }

    // A subgroup barrier cannot publish one wave's totals to another.
    totals[local] = select(0u, row.votes.y, local == row.identity.w);
    workgroupBarrier();
    if local == 0u {
        for (var i = 0u; i < WIDTH; i++) {
            row.address.w += totals[i];
        }
    }
    reports[group.x * WIDTH + local] = row;
}
