// One workgroup per contiguous binding run. Process 64 candidates at a time
// in phase order. Atomic operations collect bits, never assign draw order.
struct Command {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

@group(0) @binding(0) var<storage, read> masks: array<u32>;
@group(0) @binding(1) var<storage, read> runs: array<vec4<u32>>;
@group(0) @binding(2) var<storage, read> members: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> commands: array<Command>;
@group(0) @binding(4) var<storage, read_write> counts: array<u32>;

var<workgroup> bits: array<atomic<u32>, 2>;

@compute @workgroup_size(64)
fn compact(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let run = runs[group.x]; // first candidate, capacity, camera word offset, reserved
    let word = lane >> 5u;
    let bit = 1u << (lane & 31u);
    var written = 0u;
    for (var base = 0u; base < run.y; base += 64u) {
        if lane < 2u {
            atomicStore(&bits[lane], 0u);
        }
        workgroupBarrier();
        var member = vec2<u32>(0u);
        if base + lane < run.y {
            member = members[run.x + base + lane]; // character slot, index count
            let visible = masks[run.z + (member.x >> 5u)];
            if (visible & (1u << (member.x & 31u))) != 0u {
                atomicOr(&bits[word], bit);
            }
        }
        workgroupBarrier();
        let lower = atomicLoad(&bits[0]);
        let upper = atomicLoad(&bits[1]);
        let mine = select(lower, upper, word == 1u);
        if (mine & bit) != 0u {
            let prior = select(0u, countOneBits(lower), word == 1u);
            let dst = written + prior + countOneBits(mine & (bit - 1u));
            if dst < run.y {
                commands[run.x + dst] = Command(member.y, 2u, 0u, 0, member.x * 2u);
            }
        }
        written += countOneBits(lower) + countOneBits(upper);
        workgroupBarrier();
    }
    if lane == 0u {
        counts[group.x] = min(written, run.y);
    }
}
